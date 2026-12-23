//! Minimal MCP-style JSON-RPC over stdio: `autobuild mcp-serve`.
//! Hand-rolled JSON string handling (stdlib only, default build) is
//! enough for initialize / ping / tools/list (generated from the
//! canonical tool definitions, with inputSchema) and tools/call.
//! Execution goes through the same sandbox tools as the agent loop;
//! mutations/shell require the operator-configured approval gates.



pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Raw value token for a TOP-LEVEL key: scan tracking string
/// state (escapes) and bracket depth so nested keys and
/// `"key"` text inside string values are never mistaken for the
/// request's own keys. String values return the quoted token;
/// scalars run to the next top-level comma/brace/whitespace.
/// End (exclusive) of the JSON value starting at `v`: quoted
/// scalars end at their closing quote; composite values end at
/// their balanced close; scalars at the next top-level comma or
/// the enclosing closing bracket.
fn scan_value_end(line: &str, v: usize) -> usize {
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut esc = false;
    let mut i = v;
    while i < line.len() {
        let c = match line[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
                if depth == 0 {
                    return i + c.len_utf8();
                }
            }
        } else {
            match c {
                '"' => in_str = true,
                '{' | '[' => depth += 1,
                '}' | ']' => {
                    if depth == 0 {
                        return i;
                    }
                    depth -= 1;
                }
                ',' if depth == 0 => return i,
                _ => {}
            }
        }
        i += c.len_utf8();
    }
    line.len()
}

fn top_level_value_range(line: &str, key: &str) -> Option<(usize, usize)> {
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut esc = false;
    let mut str_start = 0usize;
    let mut i = 0usize;
    while i < line.len() {
        let c = line[i..].chars().next()?;
        let clen = c.len_utf8();
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
                if depth == 1 && &line[str_start + 1..i] == key {
                    // Key string closed at depth 1: expect ':' next.
                    let mut j = i + 1;
                    while j < line.len() {
                        let c = line[j..].chars().next()?;
                        if !c.is_whitespace() {
                            break;
                        }
                        j += c.len_utf8();
                    }
                    if line[j..].starts_with(':') {
                        let mut v = j + 1;
                        while v < line.len() {
                            let c = line[v..].chars().next()?;
                            if !c.is_whitespace() {
                                break;
                            }
                            v += c.len_utf8();
                        }
                        if v >= line.len() {
                            return None;
                        }
                        if line[v..].starts_with('"') {
                            // Quoted token: consume with escapes.
                            let mut k = v + 1;
                            let mut e2 = false;
                            while k < line.len() {
                                let ch = line[k..].chars().next()?;
                                if e2 {
                                    e2 = false;
                                } else if ch == '\\' {
                                    e2 = true;
                                } else if ch == '"' {
                                    return Some((v, k + 1));
                                }
                                k += ch.len_utf8();
                            }
                            return None;
                        }
                        let _ = v;
                        return Some((v, scan_value_end(line, v)));
                    }
                }
            }
            i += clen;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                str_start = i;
            }
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            _ => {}
        }
        i += clen;
    }
    None
}

fn top_level_raw(line: &str, key: &str) -> Option<String> {
    let (s, e) = top_level_value_range(line, key)?;
    let tok = line[s..e].trim_end().to_string();
    if tok.is_empty() {
        None
    } else {
        Some(tok)
    }
}

fn extract_id(line: &str) -> String {
    top_level_raw(line, "id").unwrap_or_else(|| "null".to_string())
}

fn extract_method(line: &str) -> Option<String> {
    let tok = top_level_raw(line, "method")?;
    let inner = tok.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.to_string())
}

/// MCP tool list generated from the canonical tool definitions
/// (single source of truth in provider::tool_definitions): each
/// entry carries name, description, and the JSON-Schema
/// inputSchema MCP clients require. Previously a hardcoded copy
/// drifted from the agent's real tool surface and had no schema.
fn tools_list_json() -> String {
    let mut out = String::from("[");
    for (i, def) in crate::provider::tool_definitions().iter().enumerate() {
        let (mcp_name, title) = match def.name {
            "list_files" => ("autobuild_list", "List Files"),
            "read_file" => ("autobuild_read", "Read File"),
            "write_file" => ("autobuild_write", "Write File"),
            "append_file" => ("autobuild_append", "Append File"),
            "edit_file" => ("autobuild_edit", "Edit File"),
            "grep" => ("autobuild_grep", "Search Workspace"),
            "stat_file" => ("autobuild_stat", "Stat File"),
            "run_shell" => ("autobuild_run", "Run Shell Command"),
            "spawn_swarm" => ("autobuild_swarm", "Spawn Swarm"),
            "web_fetch" => ("autobuild_fetch", "Fetch Web Page"),
            "web_search" => ("autobuild_search", "Search Web"),
            "apply_patch" => ("autobuild_patch", "Apply Patch"),
            "git" => ("autobuild_git", "Git"),
            "browser" => ("autobuild_browser", "Browser"),
            other => (other, other),
        };
        if i > 0 {
            out.push(',');
        }
        // Transport gating disclosed in the description (tool
        // selection is description-steered): write/edit need the
        // server's auto_approve config, shell needs allow_shell -
        // the client should learn this from tools/list, not from
        // a denied call. The model-loop definitions stay neutral
        // (approval there is a per-run flag, not server config).
        let description = match mcp_name {
            "autobuild_write" | "autobuild_edit" | "autobuild_append" => format!(
                "{} Requires the server's auto_approve config; calls are denied otherwise.",
                def.description
            ),
            "autobuild_run" => format!(
                "{} Requires the server's allow_shell config; calls are denied otherwise.",
                def.description
            ),
            _ => def.description.to_string(),
        };
        // Behavior annotations (MCP ToolAnnotations hints):
        // faithfully describe each tool's effects so clients can
        // drive confirmation UX. Reads are read-only, explicitly
        // non-destructive and idempotent (omitted hints take
        // spec defaults destructive=true/idempotent=false,
        // which would prompt-confirm read-only calls); write is
        // destructive but idempotent; edit/append destructive,
        // not idempotent (a repeated edit's find no longer
        // matches; append adds again); shell is destructive,
        // not idempotent, and open-world.
        let annotations = match mcp_name {
            "autobuild_list" | "autobuild_read" | "autobuild_grep" | "autobuild_stat" => {
                "{\"readOnlyHint\":true,\"destructiveHint\":false,\"idempotentHint\":true,\"openWorldHint\":false}"
            }
            "autobuild_write" => {
                "{\"destructiveHint\":true,\"idempotentHint\":true,\"openWorldHint\":false}"
            }
            "autobuild_edit" => "{\"destructiveHint\":true,\"openWorldHint\":false}",
            "autobuild_append" => "{\"destructiveHint\":true,\"openWorldHint\":false}",
            "autobuild_run" => "{\"destructiveHint\":true,\"openWorldHint\":true}",
            "autobuild_swarm" => "{\"destructiveHint\":true,\"openWorldHint\":false}",
            "autobuild_patch" => "{\"destructiveHint\":true,\"openWorldHint\":false}",
            "autobuild_git" => "{\"destructiveHint\":false,\"openWorldHint\":false}",
            "autobuild_browser" => {
                "{\"readOnlyHint\":true,\"destructiveHint\":false,\"idempotentHint\":true,\"openWorldHint\":true}"
            }
            "autobuild_fetch" | "autobuild_search" => {
                "{\"readOnlyHint\":true,\"destructiveHint\":false,\"idempotentHint\":true,\"openWorldHint\":true}"
            }
            _ => "",
        };
        let annotations_suffix = if annotations.is_empty() {
            String::new()
        } else {
            format!(",\"annotations\":{annotations}")
        };
        out.push_str(&format!(
            "{{\"name\":\"{}\",\"title\":\"{}\",\"description\":\"{}\",\"inputSchema\":{}{}}}",
            json_escape(mcp_name),
            json_escape(title),
            json_escape(&description),
            def.parameters,
            annotations_suffix
        ));
    }
    out.push(']');
    out
}

/// Minimal JSON string extraction for `"key": "value"` (tool names
/// and simple args in tools/call params).
fn extract_named_string(line: &str, key: &str) -> Option<String> {
    // Scope to the params object's own keys: a nested "name"
    // inside arguments (serialized first) must not misroute the
    // call. Falls back to the whole line for flat legacy shapes.
    let scope: &str = match top_level_value_range(line, "params") {
        Some((s, e)) => &line[s..e],
        None => line,
    };
    let tok = top_level_raw(scope, key)?;
    let inner = tok.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next().unwrap_or('\\')),
            c => out.push(c),
        }
    }
    Some(out)
}

/// Extract params' own balanced `arguments` object substring, or
/// `"{}"` when absent/non-object.
fn extract_arguments(line: &str) -> String {
    // Scope to params' own "arguments" key (balanced value range
    // from the top-level scanner): a nested/quoted fake earlier
    // in the line must not win over the real arguments object.
    let scope: &str = match top_level_value_range(line, "params") {
        Some((s, e)) => &line[s..e],
        None => line,
    };
    match top_level_value_range(scope, "arguments") {
        Some((s, e)) if scope[s..e].starts_with('{') => scope[s..e].to_string(),
        _ => "{}".to_string(),
    }
}

const KNOWN_TOOLS: [&str; 14] = [
    "autobuild_list",
    "autobuild_read",
    "autobuild_stat",
    "autobuild_write",
    "autobuild_append",
    "autobuild_edit",
    "autobuild_grep",
    "autobuild_run",
    "autobuild_swarm",
    "autobuild_fetch",
    "autobuild_search",
    "autobuild_patch",
    "autobuild_git",
    "autobuild_browser",
];

/// Execute a tools/call against the configured workspace.
/// Read-only tools always run; mutations require the operator's
/// auto_approve config and shell requires allow_shell (least
/// privilege per MCP security guidance for local servers).
fn call_tool(cfg: &crate::config::Config, name: &str, args: &str) -> Result<String, String> {
    use crate::agent::{
        argument_keys, invalid_bool_arg, invalid_i64_arg, invalid_u64_arg, load_pattern_file, octal_arg,
        required_string_arg, string_list_arg, typed_string_arg, unknown_arg, unknown_argument,
    };
    let ws = &cfg.workspace;
    // Closed-schema enforcement (cycle 413), mirroring the agent
    // surface: unknown argument keys are a tool error, not
    // silently ignored.
    let allowed: &[&str] = match name {
        "autobuild_list" => &["path", "limit", "recursive", "depth", "include", "exclude", "exclude_dir", "sort", "reverse", "min_size", "max_size", "files_only", "dirs_only", "min_mtime", "max_mtime", "empty_only", "executable_only", "min_links", "mode", "mode_any", "mode_all", "newer_than", "user", "group", "inum", "readable_only", "writable_only", "samefile", "min_depth", "lname", "symlinks_only", "iname", "relpath", "ipath", "ilname", "anewer", "cnewer", "min_atime", "max_atime", "min_ctime", "max_ctime", "bnewer", "min_btime", "max_btime", "min_used_days", "max_used_days", "max_links"],
        "autobuild_read" => &["path", "offset", "limit", "line"],
        "autobuild_stat" => &["path"],
        "autobuild_write" => &["path", "content", "create_only"],
        "autobuild_append" => &["path", "content"],
        "autobuild_edit" => &["path", "find", "replace", "replace_all", "occurrence"],
        "autobuild_grep" => &["pattern", "path", "limit", "case_insensitive", "context", "word", "invert", "files_only", "max_per_file", "context_before", "context_after", "count_only", "only_matching", "files_without_match", "whole_line", "binary_as_text", "exists_only", "include", "exclude", "byte_offset", "exclude_dir", "patterns", "pattern_file", "suppress_filename"],
        "autobuild_run" => &["command", "cwd", "timeout"],
        "autobuild_swarm" => &["task", "workers", "mode", "contracts"],
        "autobuild_fetch" => &["url", "max_chars"],
        "autobuild_search" => &["query", "max_results"],
        "autobuild_patch" => &["patch"],
        "autobuild_git" => &["action", "path", "branch", "name", "checkout", "create_branch", "limit"],
        "autobuild_browser" => &["action", "url", "out"],
        _ => &[],
    };
    if !allowed.is_empty() {
        if let Some(bad) = unknown_argument(args, allowed) {
            return Err(unknown_arg(name, &bad, allowed));
        }
    }
    match name {
        "autobuild_list" => {
            let limit = crate::tools::list_effective_limit(invalid_u64_arg(
                args,
                "autobuild_list",
                "limit",
                "{\"limit\":50}",
            )?);
            let root_rel = typed_string_arg(args, "autobuild_list", "path", "{\"path\":\"src\"}")?;
            let recursive = if argument_keys(args).iter().any(|k| k == "recursive") {
                invalid_bool_arg(
                    args,
                    "autobuild_list",
                    "recursive",
                    "{\"path\":\"src\",\"recursive\":false}",
                )?
            } else {
                true
            };
            let depth = invalid_u64_arg(
                args,
                "autobuild_list",
                "depth",
                "{\"path\":\"src\",\"depth\":2}",
            )?;
            if depth.is_some() && argument_keys(args).iter().any(|k| k == "recursive") {
                return Err("invalid arg: depth (autobuild_list takes recursive or depth, not both; e.g. {\"path\":\"src\",\"depth\":2})".to_string());
            }
            if depth == Some(0) {
                return Err("invalid arg: depth (autobuild_list depth must be >= 1; e.g. {\"path\":\"src\",\"depth\":2})".to_string());
            }
            let include = typed_string_arg(
                args,
                "autobuild_list",
                "include",
                "{\"include\":\"*.rs\"}",
            )?;
            let exclude = typed_string_arg(
                args,
                "autobuild_list",
                "exclude",
                "{\"exclude\":\"*.txt\"}",
            )?;
            let exclude_dir = typed_string_arg(
                args,
                "autobuild_list",
                "exclude_dir",
                "{\"exclude_dir\":\"vendor\"}",
            )?;
            let sort = typed_string_arg(args, "autobuild_list", "sort", "{\"sort\":\"size\"}")?
                .unwrap_or_else(|| "name".to_string());
            let reverse = invalid_bool_arg(
                args,
                "autobuild_list",
                "reverse",
                "{\"sort\":\"size\",\"reverse\":true}",
            )?;
            let min_size = invalid_u64_arg(
                args,
                "autobuild_list",
                "min_size",
                "{\"min_size\":50}",
            )?;
            let max_size = invalid_u64_arg(
                args,
                "autobuild_list",
                "max_size",
                "{\"max_size\":500}",
            )?;
            let files_only = invalid_bool_arg(
                args,
                "autobuild_list",
                "files_only",
                "{\"files_only\":true}",
            )?;
            let dirs_only = invalid_bool_arg(
                args,
                "autobuild_list",
                "dirs_only",
                "{\"dirs_only\":true}",
            )?;
            let min_mtime = invalid_u64_arg(
                args,
                "autobuild_list",
                "min_mtime",
                "{\"min_mtime\":1700000000}",
            )?;
            let max_mtime = invalid_u64_arg(
                args,
                "autobuild_list",
                "max_mtime",
                "{\"max_mtime\":1800000000}",
            )?;
            let empty_only = invalid_bool_arg(
                args,
                "autobuild_list",
                "empty_only",
                "{\"empty_only\":true}",
            )?;
            let executable_only = invalid_bool_arg(
                args,
                "autobuild_list",
                "executable_only",
                "{\"executable_only\":true}",
            )?;
            let readable_only = invalid_bool_arg(
                args,
                "autobuild_list",
                "readable_only",
                "{\"readable_only\":true}",
            )?;
            let writable_only = invalid_bool_arg(
                args,
                "autobuild_list",
                "writable_only",
                "{\"writable_only\":true}",
            )?;
            let symlinks_only = invalid_bool_arg(
                args,
                "autobuild_list",
                "symlinks_only",
                "{\"symlinks_only\":true}",
            )?;
            let min_links = invalid_u64_arg(
                args,
                "autobuild_list",
                "min_links",
                "{\"min_links\":2}",
            )?;
            let max_links = invalid_u64_arg(
                args,
                "autobuild_list",
                "max_links",
                "{\"max_links\":2}",
            )?;
            let mode = octal_arg(args, "autobuild_list", "mode")?;
            let mode_any = octal_arg(args, "autobuild_list", "mode_any")?;
            let mode_all = octal_arg(args, "autobuild_list", "mode_all")?;
            let newer_than = typed_string_arg(
                args,
                "autobuild_list",
                "newer_than",
                "{\"newer_than\":\"marker.txt\"}",
            )?;
            let anewer = typed_string_arg(
                args,
                "autobuild_list",
                "anewer",
                "{\"anewer\":\"marker.txt\"}",
            )?;
            let cnewer = typed_string_arg(
                args,
                "autobuild_list",
                "cnewer",
                "{\"cnewer\":\"marker.txt\"}",
            )?;
            let bnewer = typed_string_arg(
                args,
                "autobuild_list",
                "bnewer",
                "{\"bnewer\":\"marker.txt\"}",
            )?;
            let min_btime = invalid_u64_arg(
                args,
                "autobuild_list",
                "min_btime",
                "{\"min_btime\":1700000000}",
            )?;
            let max_btime = invalid_u64_arg(
                args,
                "autobuild_list",
                "max_btime",
                "{\"max_btime\":1700000000}",
            )?;
            let min_used_days = invalid_i64_arg(
                args,
                "autobuild_list",
                "min_used_days",
                "{\"min_used_days\":2}",
            )?;
            let max_used_days = invalid_i64_arg(
                args,
                "autobuild_list",
                "max_used_days",
                "{\"max_used_days\":2}",
            )?;
            let min_atime = invalid_u64_arg(
                args,
                "autobuild_list",
                "min_atime",
                "{\"min_atime\":1700000000}",
            )?;
            let max_atime = invalid_u64_arg(
                args,
                "autobuild_list",
                "max_atime",
                "{\"max_atime\":1700000000}",
            )?;
            let min_ctime = invalid_u64_arg(
                args,
                "autobuild_list",
                "min_ctime",
                "{\"min_ctime\":1700000000}",
            )?;
            let max_ctime = invalid_u64_arg(
                args,
                "autobuild_list",
                "max_ctime",
                "{\"max_ctime\":1700000000}",
            )?;
            let samefile = typed_string_arg(
                args,
                "autobuild_list",
                "samefile",
                "{\"samefile\":\"marker.txt\"}",
            )?;
            let lname = typed_string_arg(
                args,
                "autobuild_list",
                "lname",
                "{\"lname\":\"*.txt\"}",
            )?;
            let iname = typed_string_arg(
                args,
                "autobuild_list",
                "iname",
                "{\"iname\":\"*.txt\"}",
            )?;
            let relpath = typed_string_arg(
                args,
                "autobuild_list",
                "relpath",
                "{\"relpath\":\"sub/*\"}",
            )?;
            let ipath = typed_string_arg(
                args,
                "autobuild_list",
                "ipath",
                "{\"ipath\":\"SUB/*\"}",
            )?;
            let ilname = typed_string_arg(
                args,
                "autobuild_list",
                "ilname",
                "{\"ilname\":\"*.TXT\"}",
            )?;
            let user = invalid_u64_arg(
                args,
                "autobuild_list",
                "user",
                "{\"user\":1000}",
            )?;
            let group = invalid_u64_arg(
                args,
                "autobuild_list",
                "group",
                "{\"group\":1000}",
            )?;
            let inum = invalid_u64_arg(
                args,
                "autobuild_list",
                "inum",
                "{\"inum\":1704923}",
            )?;
            let min_depth = invalid_u64_arg(
                args,
                "autobuild_list",
                "min_depth",
                "{\"min_depth\":2}",
            )?;
            let list_root = crate::tools::resolve_dir_in_workspace(ws, root_rel.as_deref())
                .map_err(|e| e.to_string())?;
            let depth_opt = if let Some(d) = depth {
                Some(d as usize)
            } else if recursive {
                None
            } else {
                Some(1)
            };
            let (f, truncated, unreadable_dirs, pruned_dirs, include_skipped, exclude_skipped, exclude_dir_skipped, size_skipped, type_skipped, mtime_skipped, empty_skipped, exec_skipped, links_skipped, mode_skipped, mode_any_skipped, mode_all_skipped, newer_skipped, user_skipped, group_skipped, inum_skipped, readable_skipped, writable_skipped, samefile_skipped, min_depth_skipped, lname_skipped, symlinks_skipped, iname_skipped, relpath_skipped, ipath_skipped, ilname_skipped, anewer_skipped, cnewer_skipped, atime_skipped, ctime_skipped, bnewer_skipped, btime_skipped, used_skipped) =
                crate::tools::list_files_capped_filtered(
                    &list_root,
                    limit,
                    depth_opt,
                    include.as_deref(),
                    exclude.as_deref(),
                    exclude_dir.as_deref(),
                    &sort,
                    reverse,
                    min_size,
                    max_size,
                    files_only,
                    dirs_only,
                    min_mtime,
                    max_mtime,
                    empty_only,
                    executable_only,
                    min_links,
                    mode,
                    mode_any,
                    mode_all,
                    newer_than.as_deref(),
                    user,
                    group,
                    inum,
                    readable_only,
                    writable_only,
                    samefile.as_deref(),
                    min_depth,
                    lname.as_deref(),
                    symlinks_only,
                    iname.as_deref(),
                    relpath.as_deref(),
                    ipath.as_deref(),
                    ilname.as_deref(),
                    anewer.as_deref(),
                    cnewer.as_deref(),
                    min_atime,
                    max_atime,
                    min_ctime,
                    max_ctime,
                    bnewer.as_deref(),
                    min_btime,
                    max_btime,
                    min_used_days,
                    max_used_days,
                    max_links,
                )
                .map_err(|e| e.to_string())?;
            let mut body = if f.is_empty() {
                "(no entries)".to_string()
            } else {
                f.join("\n")
            };
            if truncated {
                body = format!("{}\n{body}", crate::tools::cap_marker(f.len(), limit, "entries"));
            }
            if unreadable_dirs > 0 {
                body.push_str(&format!(
                    "\n[skipped {unreadable_dirs} unreadable director(ies); narrow the listing]"
                ));
            }
            if pruned_dirs > 0 {
                body.push_str(&format!(
                    "\n[skipped {pruned_dirs} pruned entrie(s) (target/.git/__pycache__/.autobuild are not listed); pass an explicit path to list inside one]"
                ));
            }
            if include_skipped > 0 {
                if let Some(p) = &include {
                    body.push_str(&format!(
                        "\n[skipped {include_skipped} file(s) not matching include pattern {p:?}; pass a wider pattern or omit include]"
                    ));
                }
            }
            if exclude_skipped > 0 {
                if let Some(p) = &exclude {
                    body.push_str(&format!(
                        "\n[skipped {exclude_skipped} entrie(s) matching exclude pattern {p:?}; pass a narrower pattern or omit exclude]"
                    ));
                }
            }
            if exclude_dir_skipped > 0 {
                if let Some(p) = &exclude_dir {
                    body.push_str(&format!(
                        "\n[skipped {exclude_dir_skipped} entrie(s) in director(ies) excluded by exclude_dir pattern {p:?}; pass a narrower pattern or omit exclude_dir]"
                    ));
                }
            }
            if size_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_size_marker(min_size, max_size, size_skipped)
                ));
            }
            if type_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_type_marker(files_only, type_skipped)
                ));
            }
            if mtime_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_mtime_marker(min_mtime, max_mtime, mtime_skipped)
                ));
            }
            if empty_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_empty_marker(empty_skipped)
                ));
            }
            if exec_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_exec_marker(exec_skipped)
                ));
            }
            if links_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_links_marker(min_links, max_links, links_skipped)
                ));
            }
            if mode_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_mode_marker(mode, mode_skipped)
                ));
            }
            if mode_any_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_mode_any_marker(mode_any, mode_any_skipped)
                ));
            }
            if mode_all_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_mode_all_marker(mode_all, mode_all_skipped)
                ));
            }
            if newer_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_newer_marker(newer_than.as_deref(), newer_skipped)
                ));
            }
            if user_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_user_marker(user, user_skipped)
                ));
            }
            if group_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_group_marker(group, group_skipped)
                ));
            }
            if inum_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_inum_marker(inum, inum_skipped)
                ));
            }
            if readable_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_readable_marker(readable_skipped)
                ));
            }
            if writable_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_writable_marker(writable_skipped)
                ));
            }
            if samefile_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_samefile_marker(samefile.as_deref(), samefile_skipped)
                ));
            }
            if min_depth_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_min_depth_marker(min_depth, min_depth_skipped)
                ));
            }
            if lname_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_lname_marker(lname.as_deref(), lname_skipped)
                ));
            }
            if symlinks_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_symlinks_marker(symlinks_skipped)
                ));
            }
            if iname_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_iname_marker(iname.as_deref(), iname_skipped)
                ));
            }
            if relpath_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_relpath_marker(relpath.as_deref(), relpath_skipped)
                ));
            }
            if ipath_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_ipath_marker(ipath.as_deref(), ipath_skipped)
                ));
            }
            if ilname_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_ilname_marker(ilname.as_deref(), ilname_skipped)
                ));
            }
            if anewer_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_anewer_marker(anewer.as_deref(), anewer_skipped)
                ));
            }
            if cnewer_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_cnewer_marker(cnewer.as_deref(), cnewer_skipped)
                ));
            }
            if atime_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_atime_marker(min_atime, max_atime, atime_skipped)
                ));
            }
            if ctime_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_ctime_marker(min_ctime, max_ctime, ctime_skipped)
                ));
            }
            if bnewer_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_bnewer_marker(bnewer.as_deref(), bnewer_skipped)
                ));
            }
            if btime_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_btime_marker(min_btime, max_btime, btime_skipped)
                ));
            }
            if used_skipped > 0 {
                body.push_str(&format!(
                    "\n{}",
                    crate::tools::list_used_marker(min_used_days, max_used_days, used_skipped)
                ));
            }
            Ok(body)
        }
        "autobuild_read" => {
            let path = required_string_arg(
                args,
                "autobuild_read",
                "path",
                "path",
                "{\"path\":\"a.txt\"}",
            )?;
            let offset = invalid_u64_arg(
                args,
                "autobuild_read",
                "offset",
                "{\"path\":\"a.txt\",\"offset\":100}",
            )?
            .unwrap_or(0) as usize;
            let limit = crate::tools::read_effective_limit(invalid_u64_arg(
                args,
                "autobuild_read",
                "limit",
                "{\"path\":\"a.txt\",\"limit\":100}",
            )?);
            let line = invalid_i64_arg(
                args,
                "autobuild_read",
                "line",
                "{\"path\":\"a.txt\",\"line\":10}",
            )?;
            if line.is_some() && offset > 0 {
                return Err("invalid arg: line (autobuild_read takes offset or line, not both; e.g. {\"path\":\"a.txt\",\"line\":10})".to_string());
            }
            if let Some(l) = line {
                let (text, has_more, total, start_line) = if l < 0 {
                    let (t, h, total, start) = crate::tools::read_line_tail_capped(
                        ws,
                        &path,
                        l.unsigned_abs() as usize,
                        limit,
                    )
                    .map_err(|e| e.to_string())?;
                    (t, h, Some(total), start)
                } else {
                    let sl = (l as usize).max(1);
                    let (t, h, total) =
                        crate::tools::read_line_range_capped(ws, &path, sl, limit)
                            .map_err(|e| e.to_string())?;
                    (t, h, total, sl)
                };
                return Ok(if has_more {
                    let shown = text.chars().count();
                    let next_line = start_line
                        + text.matches('\n').count()
                        + if text.is_empty() || text.ends_with('\n') {
                            0
                        } else {
                            1
                        };
                    format!(
                        "{}\n{}",
                        text,
                        crate::tools::read_line_page_marker(shown, next_line)
                    )
                } else if text.is_empty() {
                    match total {
                        Some(0) | None => crate::tools::read_empty_file_marker(),
                        Some(t) => crate::tools::read_line_eof_marker(start_line, t),
                    }
                } else {
                    text
                });
            }
            crate::tools::read_range_capped(ws, &path, offset, limit)
                .map(|(text, has_more)| {
                    if has_more {
                        let shown = text.chars().count();
                        format!("{}\n{}", text, crate::tools::read_page_marker(shown, offset))
                    } else if text.is_empty() && offset > 0 {
                        crate::tools::read_page_eof_marker(offset)
                    } else if text.is_empty() {
                        crate::tools::read_empty_file_marker()
                    } else {
                        text
                    }
                })
                .map_err(|e| e.to_string())
        }
        "autobuild_grep" => {
            let pattern = required_string_arg(
                args,
                "autobuild_grep",
                "pattern",
                "pattern",
                "{\"pattern\":\"needle\"}",
            )?;
            let limit = crate::tools::grep_effective_limit(
                invalid_u64_arg(
                    args,
                    "autobuild_grep",
                    "limit",
                    "{\"pattern\":\"needle\",\"limit\":10}",
                )?,
                100,
            );
            let root_rel =
                typed_string_arg(args, "autobuild_grep", "path", "{\"pattern\":\"needle\",\"path\":\"src\"}")?;
            let case_insensitive = invalid_bool_arg(
                args,
                "autobuild_grep",
                "case_insensitive",
                "{\"pattern\":\"needle\",\"case_insensitive\":true}",
            )?;
            let context = crate::tools::grep_context_effective(invalid_u64_arg(
                args,
                "autobuild_grep",
                "context",
                "{\"pattern\":\"needle\",\"context\":2}",
            )?);
            let word = invalid_bool_arg(
                args,
                "autobuild_grep",
                "word",
                "{\"pattern\":\"needle\",\"word\":true}",
            )?;
            let invert = invalid_bool_arg(
                args,
                "autobuild_grep",
                "invert",
                "{\"pattern\":\"needle\",\"invert\":true}",
            )?;
            let files_only = invalid_bool_arg(
                args,
                "autobuild_grep",
                "files_only",
                "{\"pattern\":\"needle\",\"files_only\":true}",
            )?;
            let count_only = invalid_bool_arg(
                args,
                "autobuild_grep",
                "count_only",
                "{\"pattern\":\"needle\",\"count_only\":true}",
            )?;
            let only_matching = invalid_bool_arg(
                args,
                "autobuild_grep",
                "only_matching",
                "{\"pattern\":\"needle\",\"only_matching\":true}",
            )?;
            let files_without_match = invalid_bool_arg(
                args,
                "autobuild_grep",
                "files_without_match",
                "{\"pattern\":\"needle\",\"files_without_match\":true}",
            )?;
            let whole_line = invalid_bool_arg(
                args,
                "autobuild_grep",
                "whole_line",
                "{\"pattern\":\"needle\",\"whole_line\":true}",
            )?;
            let binary_as_text = invalid_bool_arg(
                args,
                "autobuild_grep",
                "binary_as_text",
                "{\"pattern\":\"needle\",\"binary_as_text\":true}",
            )?;
            let exists_only = invalid_bool_arg(
                args,
                "autobuild_grep",
                "exists_only",
                "{\"pattern\":\"needle\",\"exists_only\":true}",
            )?;
            let mut patterns = string_list_arg(
                args,
                "autobuild_grep",
                "patterns",
                "{\"pattern\":\"TODO\",\"patterns\":[\"FIXME\"]}",
            )?
            .unwrap_or_default();
            let pattern_file = typed_string_arg(
                args,
                "autobuild_grep",
                "pattern_file",
                "{\"pattern\":\"TODO\",\"pattern_file\":\"patterns.txt\"}",
            )?;
            if let Some(pf) = &pattern_file {
                patterns.extend(load_pattern_file(ws, pf)?);
            }
            let suppress_filename = invalid_bool_arg(
                args,
                "autobuild_grep",
                "suppress_filename",
                "{\"pattern\":\"needle\",\"suppress_filename\":true}",
            )?;
            let include = typed_string_arg(
                args,
                "autobuild_grep",
                "include",
                "{\"pattern\":\"needle\",\"include\":\"*.rs\"}",
            )?;
            let exclude = typed_string_arg(
                args,
                "autobuild_grep",
                "exclude",
                "{\"pattern\":\"needle\",\"exclude\":\"b.txt\"}",
            )?;
            let byte_offset = invalid_bool_arg(
                args,
                "autobuild_grep",
                "byte_offset",
                "{\"pattern\":\"needle\",\"byte_offset\":true}",
            )?;
            let exclude_dir = typed_string_arg(
                args,
                "autobuild_grep",
                "exclude_dir",
                "{\"pattern\":\"needle\",\"exclude_dir\":\"vendor\"}",
            )?;
            let max_per_file = crate::tools::grep_max_per_file_effective(invalid_u64_arg(
                args,
                "autobuild_grep",
                "max_per_file",
                "{\"pattern\":\"needle\",\"max_per_file\":1}",
            )?);
            let context_before = crate::tools::grep_context_effective(invalid_u64_arg(
                args,
                "autobuild_grep",
                "context_before",
                "{\"pattern\":\"needle\",\"context_before\":2}",
            )?);
            let context_after = crate::tools::grep_context_effective(invalid_u64_arg(
                args,
                "autobuild_grep",
                "context_after",
                "{\"pattern\":\"needle\",\"context_after\":2}",
            )?);
            let search_root = crate::tools::resolve_dir_in_workspace(ws, root_rel.as_deref())
                .map_err(|e| e.to_string())?;
            crate::tools::grep_capped(&search_root, &pattern, limit, case_insensitive, context, word, invert, files_only, max_per_file, context_before, context_after, count_only, only_matching, files_without_match, whole_line, binary_as_text, exists_only, include, exclude, byte_offset, exclude_dir, patterns, suppress_filename)
                .map(|(hits, truncated, n)| {
                    if exists_only {
                        let base = if n > 0 { "found" } else { "(no matches)" };
                        return if hits.is_empty() {
                            base.to_string()
                        } else {
                            format!("{base}\n{}", hits.join("\n"))
                        };
                    }
                    let body = hits.join("\n");
                    if truncated {
                        let what = if files_only || count_only || files_without_match { "files" } else { "matches" };
                        format!("{}\n{body}", crate::tools::cap_marker(n + 1, limit, what))
                    } else {
                        body
                    }
                })
                .map_err(|e| e.to_string())
        }
        "autobuild_stat" => {
            let path = required_string_arg(
                args,
                "autobuild_stat",
                "path",
                "path",
                "{\"path\":\"a.txt\"}",
            )?;
            let info = crate::tools::stat_file(ws, &path).map_err(|e| e.to_string())?;
            Ok(crate::tools::format_stat(&info))
        }
        "autobuild_write" => {
            if !cfg.auto_approve {
                return Err(
                    "denied: write requires approval (launch mcp-serve with auto_approve config)"
                        .to_string(),
                );
            }
            let path = required_string_arg(
                args,
                "autobuild_write",
                "path",
                "path, content",
                "{\"path\":\"a.txt\",\"content\":\"...\"}",
            )?;
            let content = required_string_arg(
                args,
                "autobuild_write",
                "content",
                "path, content",
                "{\"path\":\"a.txt\",\"content\":\"...\"}",
            )?;
            let create_only = invalid_bool_arg(
                args,
                "autobuild_write",
                "create_only",
                "{\"path\":\"a.txt\",\"content\":\"...\",\"create_only\":true}",
            )?;
            let before = crate::agent::bounded_before_image(ws, &path);
            crate::tools::write_file(ws, &path, &content, true, create_only)
                .map(|p| {
                    crate::agent::with_diff_preview(
                        ws,
                        &path,
                        before,
                        format!("wrote {}", p.display()),
                    )
                })
                .map_err(|e| e.to_string())
        }
        "autobuild_append" => {
            if !cfg.auto_approve {
                return Err(
                    "denied: append requires approval (launch mcp-serve with auto_approve config)"
                        .to_string(),
                );
            }
            let path = required_string_arg(
                args,
                "autobuild_append",
                "path",
                "path, content",
                "{\"path\":\"a.txt\",\"content\":\"...\"}",
            )?;
            let content = required_string_arg(
                args,
                "autobuild_append",
                "content",
                "path, content",
                "{\"path\":\"a.txt\",\"content\":\"...\"}",
            )?;
            let before = crate::agent::bounded_before_image(ws, &path);
            crate::tools::append_file(ws, &path, &content, true)
                .map(|p| {
                    crate::agent::with_diff_preview(
                        ws,
                        &path,
                        before,
                        format!("appended {}", p.display()),
                    )
                })
                .map_err(|e| e.to_string())
        }
        "autobuild_edit" => {
            if !cfg.auto_approve {
                return Err(
                    "denied: edit requires approval (launch mcp-serve with auto_approve config)"
                        .to_string(),
                );
            }
            let path = required_string_arg(
                args,
                "autobuild_edit",
                "path",
                "path, find, replace",
                "{\"path\":\"a.txt\",\"find\":\"old\",\"replace\":\"new\"}",
            )?;
            let find = required_string_arg(
                args,
                "autobuild_edit",
                "find",
                "path, find, replace",
                "{\"path\":\"a.txt\",\"find\":\"old\",\"replace\":\"new\"}",
            )?;
            let replace = typed_string_arg(
                args,
                "autobuild_edit",
                "replace",
                "{\"path\":\"a.txt\",\"find\":\"old\",\"replace\":\"new\"}",
            )?
            .unwrap_or_default();
            let replace_all = invalid_bool_arg(
                args,
                "autobuild_edit",
                "replace_all",
                "{\"path\":\"a.txt\",\"find\":\"old\",\"replace\":\"new\",\"replace_all\":true}",
            )?;
            let occurrence = invalid_u64_arg(
                args,
                "autobuild_edit",
                "occurrence",
                "{\"path\":\"a.txt\",\"find\":\"old\",\"replace\":\"new\",\"occurrence\":2}",
            )?;
            if occurrence == Some(0) {
                return Err("invalid arg: occurrence (autobuild_edit occurrence must be >= 1; e.g. {\"path\":\"a.txt\",\"find\":\"old\",\"replace\":\"new\",\"occurrence\":2})".to_string());
            }
            if occurrence.is_some() && replace_all {
                return Err("invalid arg: occurrence (autobuild_edit takes occurrence or replace_all, not both; e.g. {\"path\":\"a.txt\",\"find\":\"old\",\"replace\":\"new\",\"occurrence\":2})".to_string());
            }
            let before = crate::agent::bounded_before_image(ws, &path);
            crate::tools::edit_replace(ws, &path, &find, &replace, true, replace_all, occurrence.map(|n| usize::try_from(n).unwrap_or(usize::MAX)))
                .map(|(p, count)| {
                    crate::agent::with_diff_preview(
                        ws,
                        &path,
                        before,
                        format!("edited {} ({count} replacement(s))", p.display()),
                    )
                })
                .map_err(|e| e.to_string())
        }
        "autobuild_run" => {
            if !cfg.allow_shell {
                return Err(
                    "denied: shell is opt-in (launch mcp-serve with allow_shell config)"
                        .to_string(),
                );
            }
            let command = required_string_arg(
                args,
                "autobuild_run",
                "command",
                "command",
                "{\"command\":\"cargo test\"}",
            )?;
            let cwd = typed_string_arg(
                args,
                "autobuild_run",
                "cwd",
                "{\"command\":\"cargo test\",\"cwd\":\"crates/foo\"}",
            )?
            .unwrap_or_default();
            let timeout = crate::tools::shell_timeout_effective(
                invalid_u64_arg(
                    args,
                    "autobuild_run",
                    "timeout",
                    "{\"command\":\"cargo test\",\"timeout\":60}",
                )?,
                cfg.shell_timeout,
            );
            // Nonzero exit (or signal/timeout kill) is a failed
            // tool call on this surface: surface it as Err so the
            // result carries isError=true, text (with the
            // [exit N] footer) preserved either way.
            match crate::tools::run_shell_status_in(ws, &cwd, &command, true, timeout) {
                Ok((text, Some(0))) => Ok(text),
                Ok((text, _)) => Err(text),
                Err(e) => Err(e.to_string()),
            }
        }

        "autobuild_fetch" => {
            let url = required_string_arg(
                args,
                "autobuild_fetch",
                "url",
                "url",
                "{\"url\":\"https://example.com/spec\"}",
            )?;
            let allowlist = crate::agent::web_allowlist(cfg);
            if allowlist.is_empty() {
                return Err("web_fetch: no host allowlist configured — set web_allowlist in config or AUTOBUILD_WEB_ALLOWLIST (comma-separated hosts); fetch refuses by default".to_string());
            }
            let resp = crate::web::fetch_url(&url, &allowlist).map_err(|e| e.to_string())?;
            let body = if resp.content_type.as_deref().map(|c| c.contains("html")).unwrap_or(false) {
                crate::web::html_to_text(&resp.body)
            } else {
                resp.body.clone()
            };
            Ok(format!(
                "status {} final_url={} content_type={}\n{}",
                resp.status,
                resp.final_url,
                resp.content_type.as_deref().unwrap_or("-"),
                crate::agent::truncate(&body, 8000)
            ))
        }
        "autobuild_search" => {
            let query = required_string_arg(
                args,
                "autobuild_search",
                "query",
                "query",
                "{\"query\":\"rust async book\"}",
            )?;
            let max_results = invalid_u64_arg(args, "autobuild_search", "max_results", "{}")?
                .unwrap_or(5) as usize;
            let results = crate::web::search(&query, &crate::agent::web_allowlist(cfg), max_results)
                .map_err(|e| e.to_string())?;
            if results.is_empty() {
                return Ok(format!(
                    "web_search: no results parsed for {query:?} (backend layout may have changed; nothing invented)"
                ));
            }
            let mut out = String::new();
            for (i, r) in results.iter().enumerate() {
                out.push_str(&format!("[{}] {} — {}\n    {}\n", i + 1, r.title, r.url, crate::agent::truncate(&r.snippet, 300)));
            }
            Ok(out)
        }
        "autobuild_swarm" => {
            let agent = crate::agent::Agent::new(cfg);
            agent.spawn_swarm_tool(args, cfg.auto_approve, &|c: &crate::config::Config| {
                crate::provider::provider_from_config(c)
            })
        }

        "autobuild_patch" => {
            if !cfg.auto_approve {
                return Err("denied: patch requires the server's auto_approve config".to_string());
            }
            let patch = required_string_arg(args, "autobuild_patch", "patch", "patch", "{}")?;
            let out = crate::registry::apply_patch(ws, &patch).map_err(|e| e.to_string())?;
            Ok(format!(
                "applied patch: {} file(s) +{}/-{} created={:?} deleted={:?}",
                out.files_changed.len(), out.insertions, out.deletions, out.created, out.deleted
            ))
        }
        "autobuild_git" => {
            let action = required_string_arg(args, "autobuild_git", "action", "action", "{\"action\":\"status\"}")?;
            match action.as_str() {
                "status" => crate::git::status(ws).map_err(|e| e.to_string()),
                "diff" => crate::git::diff(ws).map_err(|e| e.to_string()),
                "log" => {
                    let limit = invalid_u64_arg(args, "autobuild_git", "limit", "{}")?.unwrap_or(10).min(50) as usize;
                    crate::git::log(ws, limit)
                        .map(|cs| cs.iter().map(|c| format!("{} {}", c.hash, c.subject)).collect::<Vec<_>>().join("\n"))
                        .map_err(|e| e.to_string())
                }
                "branches" => crate::git::branches(ws).map(|bs| bs.join("\n")).map_err(|e| e.to_string()),
                "worktrees" => crate::git::list_worktrees(ws).map(|bs| bs.join("\n")).map_err(|e| e.to_string()),
                "add_worktree" | "create_branch" => {
                    if !cfg.auto_approve {
                        return Err("denied: git mutations require the server's auto_approve config".to_string());
                    }
                    if action == "add_worktree" {
                        let path = required_string_arg(args, "autobuild_git", "path", "path", "{}")?;
                        let branch = required_string_arg(args, "autobuild_git", "branch", "branch", "{}")?;
                        let create = crate::agent::arg_bool(args, "create_branch");
                        crate::git::add_worktree(ws, std::path::Path::new(&path), &branch, create)
                            .map(|abs| format!("worktree created: {}", abs.display()))
                            .map_err(|e| e.to_string())
                    } else {
                        let name = required_string_arg(args, "autobuild_git", "name", "name", "{}")?;
                        let checkout = crate::agent::arg_bool(args, "checkout");
                        crate::git::create_branch(ws, &name, checkout)
                            .map(|_| format!("branch created: {name}"))
                            .map_err(|e| e.to_string())
                    }
                }
                other => Err(format!("unknown git action: {other}")),
            }
        }
        "autobuild_browser" => {
            let url = required_string_arg(args, "autobuild_browser", "url", "url", "{}")?;
            let action = crate::agent::arg_string(args, "action").unwrap_or_else(|| "load".to_string());
            let browser = crate::browser::Browser::detect()
                .ok_or_else(|| "no headless browser found (set AUTOBUILD_CHROME or install google-chrome/chromium)".to_string())?
                .with_allowlist(crate::agent::web_allowlist(cfg));
            match action.as_str() {
                "load" => {
                    let dom = browser.dump_dom(&url).map_err(|e| e.to_string())?;
                    Ok(format!("url={url}\n{}", crate::agent::truncate(&crate::web::html_to_text(&dom), 8000)))
                }
                "screenshot" => {
                    let out_rel = crate::agent::arg_string(args, "out").unwrap_or_else(|| ".autobuild/browser-shot.png".to_string());
                    let abs = crate::sandbox::resolve_inside(ws, &out_rel).map_err(|e| e.to_string())?;
                    let shot = browser.screenshot(&url, &abs).map_err(|e| e.to_string())?;
                    Ok(format!("screenshot {} ({} bytes, {}x{})", shot.path.display(), shot.bytes, shot.width, shot.height))
                }
                other => Err(format!("unknown browser action: {other}")),
            }
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

/// Handle one JSON-RPC line (discovery only: initialize / ping /
/// tools/list). `None` for non-JSON input (ignored on the wire).
/// Tool execution needs a configured server — see
/// `handle_line_with_config` (used by `serve`).
pub fn handle_line(line: &str) -> Option<String> {
    handle_line_inner(line, None)
}

/// Handle one JSON-RPC line against a configured workspace.
/// `tools/call` executes read-only tools unconditionally and
/// gates mutations/shell on the operator's config (auto_approve /
/// allow_shell) — the stdio transport limits callers to the
/// connected client, and least privilege applies within it.
pub fn handle_line_with_config(line: &str, cfg: &crate::config::Config) -> Option<String> {
    handle_line_inner(line, Some(cfg))
}

fn handle_line_inner(line: &str, cfg: Option<&crate::config::Config>) -> Option<String> {
    // Batch/array payloads are not supported (one JSON-RPC
    // object per line): answer -32600 with id null instead of
    // silently ignoring, which would hang a waiting client.
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('[') {
        return Some(
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"invalid request: batch payloads are not supported; send one JSON-RPC object per line"}}"#
                .to_string(),
        );
    }
    // No extractable method: an object without "method" is an
    // invalid request (-32600, id preserved); anything else is
    // unparseable as JSON-RPC (-32700, id null). Both must be
    // answered - silence hangs a waiting client (cycle 389
    // batch class, extended to garbage/methodless lines).
    let method = match extract_method(line) {
        Some(m) => m,
        None => {
            if trimmed.starts_with('{') {
                let id = extract_id(line);
                return Some(format!(
                    r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32600,"message":"invalid request: missing method"}}}}"#
                ));
            }
            return Some(
                r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error: not a JSON-RPC request object"}}"#
                    .to_string(),
            );
        }
    };
    // JSON-RPC notification (no "id" member): the server MUST NOT
    // reply — including not executing unacknowledged tools/call
    // notifications. MCP legacy clients send
    // notifications/initialized immediately after initialize.
    if top_level_raw(line, "id").is_none() {
        return None;
    }
    let id = extract_id(line);
    let result = match method.as_str() {
        "initialize" => {
            // Version negotiation (MCP lifecycle spec): echo a
            // supported requested version verbatim; a present but
            // unsupported version gets the latest supported; an
            // absent one keeps the legacy 2024-11-05 default.
            // Supported set matches the implemented surface
            // (initialize/tools/list/tools/call/ping/errors).
            let requested = extract_named_string(line, "protocolVersion")
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty() && v.len() <= 64);
            let version = match requested.as_deref() {
                Some(v @ ("2025-06-18" | "2024-11-05")) => v.to_string(),
                Some(_) => "2025-06-18".to_string(),
                None => "2024-11-05".to_string(),
            };
            format!(
                r#"{{"protocolVersion":"{}","capabilities":{{"tools":{{}}}},"serverInfo":{{"name":"Autobuild","title":"Autobuild","version":"{}"}},"instructions":"Workspace-scoped coding tools; paths are workspace-relative. Write/edit/append require the server auto_approve config; shell requires allow_shell config."}}"#,
                json_escape(&version),
                crate::theme::VERSION
            )
        }
        "ping" => "{}".to_string(),
        "tools/list" => {
            // Pagination: this server never issues cursors
            // (single-page list of 8 tools), so any presented
            // cursor is invalid -> -32602 per the pagination
            // spec, instead of silently returning page 1 again.
            let scope: &str = match top_level_value_range(line, "params") {
                Some((s, e)) => &line[s..e],
                None => line,
            };
            if let Some(raw) = top_level_raw(scope, "cursor") {
                if raw != "null" {
                    return Some(format!(
                        r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32602,"message":"invalid cursor: this server does not paginate tools/list"}}}}"#
                    ));
                }
            }
            format!("{{\"tools\":{}}}", tools_list_json())
        }
        "tools/call" => {
            let Some(cfg) = cfg else {
                return Some(format!(
                    r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32602,"message":"tools/call requires a configured server (mcp-serve)"}}}}"#
                ));
            };
            let tool_name = extract_named_string(line, "name").unwrap_or_default();
            if !KNOWN_TOOLS.contains(&tool_name.as_str()) {
                return Some(format!(
                    r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32602,"message":"unknown tool: {}"}}}}"#,
                    json_escape(&tool_name)
                ));
            }
            let args = extract_arguments(line);
            let (text, is_error) = match call_tool(cfg, &tool_name, &args) {
                Ok(t) => (t, false),
                Err(e) => (e, true),
            };
            format!(
                "{{\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}}],\"isError\":{}}}",
                json_escape(&text),
                is_error
            )
        }
        other => {
            return Some(format!(
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"method not found: {}"}}}}"#,
                json_escape(other)
            ))
        }
    };
    Some(format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#))
}

/// Maximum MCP request line bytes accepted (excluding the
/// newline terminator). Legitimate tools/call payloads (file
/// writes) are far below this; the bound exists so a client
/// cannot OOM the server with one giant line.
pub const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;

pub enum LineRead {
    Line(String),
    TooLong,
    /// Bytes were not valid UTF-8 (MCP messages MUST be UTF-8):
    /// the line is rejected, never lossily mangled and processed.
    InvalidUtf8,
    Eof,
}

/// Read one newline-terminated line with at most `cap` content
/// bytes retained. Over-cap lines are consumed through their
/// newline without being materialized (reader resyncs for the
/// next request); a final unterminated line at EOF is returned.
pub fn read_bounded_line(
    reader: &mut impl std::io::BufRead,
    cap: usize,
) -> std::io::Result<LineRead> {
    let mut buf: Vec<u8> = Vec::new();
    let mut overflow = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if overflow {
                return Ok(LineRead::TooLong);
            }
            if buf.is_empty() {
                return Ok(LineRead::Eof);
            }
            return Ok(match String::from_utf8(buf) {
                Ok(text) => LineRead::Line(text),
                Err(_) => LineRead::InvalidUtf8,
            });
        }
        match available.iter().position(|b| *b == b'\n') {
            Some(pos) => {
                let seg = &available[..pos];
                if !overflow {
                    if buf.len() + seg.len() > cap {
                        overflow = true;
                    } else {
                        buf.extend_from_slice(seg);
                    }
                }
                reader.consume(pos + 1);
                if overflow {
                    return Ok(LineRead::TooLong);
                }
                let mut text = match String::from_utf8(buf) {
                    Ok(t) => t,
                    Err(_) => return Ok(LineRead::InvalidUtf8),
                };
                if text.ends_with('\r') {
                    text.pop();
                }
                return Ok(LineRead::Line(text));
            }
            None => {
                let n = available.len();
                if !overflow {
                    if buf.len() + n > cap {
                        overflow = true;
                        buf.clear();
                    } else {
                        buf.extend_from_slice(available);
                    }
                }
                reader.consume(n);
            }
        }
    }
}

/// Serve loop over generic IO (testable without a TTY/pipe).
/// Write failures (client disconnect → EPIPE) exit the loop
/// gracefully instead of panicking via println!.
/// Operator trace gate (env AUTOBUILD_MCP_TRACE, shared
/// boolean vocabulary): stdio servers are otherwise silent,
/// leaving client misbehavior invisible to the operator.
/// Default off — stdout is never touched either way.
pub(crate) const MCP_TRACE_ENV: &str = "AUTOBUILD_MCP_TRACE";

fn trace_enabled_from(v: Option<String>) -> bool {
    v.map(|s| crate::config::config_bool_enabled(&s))
        .unwrap_or(false)
}

fn mcp_trace_enabled() -> bool {
    trace_enabled_from(std::env::var(MCP_TRACE_ENV).ok())
}

fn trace_fields(line: &str) -> (String, String) {
    let method: String = extract_method(line)
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let id: String = extract_id(line)
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    (method, id)
}

fn trace_line(line: &str) {
    let (method, id) = trace_fields(line);
    eprintln!("mcp: method={method} id={id}");
}

pub fn serve_io<R: std::io::BufRead, W: std::io::Write>(
    input: &mut R,
    writer: &mut W,
    cfg: &crate::config::Config,
) {
    serve_io_traced(input, writer, cfg, false);
}

pub fn serve_io_traced<R: std::io::BufRead, W: std::io::Write>(
    input: &mut R,
    writer: &mut W,
    cfg: &crate::config::Config,
    trace: bool,
) {
    loop {
        match read_bounded_line(input, MAX_LINE_BYTES) {
            Ok(LineRead::Line(line)) => {
                if trace {
                    trace_line(&line);
                }
                if let Some(resp) = handle_line_with_config(&line, cfg) {
                    if writeln!(writer, "{resp}").is_err() || writer.flush().is_err() {
                        return;
                    }
                }
            }
            Ok(LineRead::TooLong) => {
                if trace {
                    eprintln!("mcp: rejected oversized line (>{MAX_LINE_BYTES} bytes)");
                }
                if writeln!(
                    writer,
                    "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32700,\"message\":\"parse error: request line exceeds {} byte limit\"}}}}",
                    MAX_LINE_BYTES
                )
                .is_err()
                    || writer.flush().is_err()
                {
                    return;
                }
            }
            Ok(LineRead::InvalidUtf8) => {
                if trace {
                    eprintln!("mcp: rejected invalid UTF-8 line");
                }
                if writeln!(
                    writer,
                    "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32700,\"message\":\"parse error: invalid UTF-8 in request line\"}}}}"
                )
                .is_err()
                    || writer.flush().is_err()
                {
                    return;
                }
            }
            Ok(LineRead::Eof) => return,
            Err(_) => return,
        }
    }
}

pub fn serve(cfg: &crate::config::Config) {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut stdout = std::io::stdout();
    serve_io_traced(&mut input, &mut stdout, cfg, mcp_trace_enabled());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "http")]
    #[test]
    fn tools_list_json_structure_pins() {
        // Direct pins (cycle 870): the generated tools/list
        // payload had only composed process coverage. It must
        // parse as JSON with exactly the eight known tools,
        // each carrying an inputSchema; gating disclosures
        // ride the write/edit/append/run descriptions; and
        // annotations match each tool's effect class.
        let v: serde_json::Value =
            serde_json::from_str(&tools_list_json()).expect("tools list parses");
        let arr = v.as_array().expect("array");
        assert_eq!(arr.len(), KNOWN_TOOLS.len());
        let names: Vec<&str> = arr
            .iter()
            .map(|e| e["name"].as_str().expect("name"))
            .collect();
        for want in KNOWN_TOOLS {
            assert!(names.contains(&want), "missing {want}: {names:?}");
        }
        for e in arr {
            assert!(e["inputSchema"].is_object(), "schema for {}", e["name"]);
            assert!(e["title"].as_str().is_some_and(|t| !t.is_empty()));
            assert!(e["description"].as_str().is_some_and(|d| !d.is_empty()));
        }
        let by_name = |n: &str| arr.iter().find(|e| e["name"] == n).unwrap();
        for n in ["autobuild_write", "autobuild_edit", "autobuild_append"] {
            let d = by_name(n)["description"].as_str().unwrap();
            assert!(d.ends_with("Requires the server's auto_approve config; calls are denied otherwise."), "{n}: {d}");
        }
        let d = by_name("autobuild_run")["description"].as_str().unwrap();
        assert!(d.ends_with("Requires the server's allow_shell config; calls are denied otherwise."), "{d}");
        assert!(!by_name("autobuild_list")["description"]
            .as_str()
            .unwrap()
            .contains("Requires the server's"));

        assert_eq!(by_name("autobuild_list")["annotations"]["readOnlyHint"], true);
        assert_eq!(by_name("autobuild_read")["annotations"]["readOnlyHint"], true);
        assert_eq!(by_name("autobuild_write")["annotations"]["destructiveHint"], true);
        assert_eq!(by_name("autobuild_write")["annotations"]["idempotentHint"], true);
        assert_eq!(by_name("autobuild_edit")["annotations"]["destructiveHint"], true);
        assert!(by_name("autobuild_edit")["annotations"].get("idempotentHint").is_none());
        assert_eq!(by_name("autobuild_run")["annotations"]["openWorldHint"], true);
    }

    #[test]
    fn trace_core_pins() {
        // Direct pins (cycle 869): the extracted trace cores
        // had only composed serve-loop coverage. The env
        // gate shares config_bool_enabled's truthy set;
        // trace fields strip control chars from the raw
        // method/id tokens (escapes survive verbatim).
        assert!(!trace_enabled_from(None));
        for v in ["1", "true", "TRUE", " yes ", "on", "On"] {
            assert!(trace_enabled_from(Some(v.to_string())), "{v:?}");
        }
        for v in ["0", "false", "", "enabled", "2", "off"] {
            assert!(!trace_enabled_from(Some(v.to_string())), "{v:?}");
        }

        assert_eq!(
            trace_fields(r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#),
            ("ping".to_string(), "7".to_string())
        );
        assert_eq!(
            trace_fields(r#"{"id":"abc"}"#),
            ("".to_string(), "\"abc\"".to_string())
        );
        assert_eq!(
            trace_fields("{\"id\":\"a\u{1}b\",\"method\":\"c\u{1}d\"}"),
            ("cd".to_string(), "\"ab\"".to_string())
        );
        assert_eq!(
            trace_fields(r#"{"id":1,"method":"a\"b"}"#),
            ("a\\\"b".to_string(), "1".to_string())
        );
        assert_eq!(trace_fields(""), ("".to_string(), "null".to_string()));
    }

    #[test]
    fn extract_id_and_method_pins() {
        // Direct pins (cycle 868): the id/method extractors
        // had only composed handler coverage. extract_id
        // echoes the raw token verbatim (quotes kept) and
        // defaults to "null"; extract_method strips only the
        // outer quotes - escapes inside survive verbatim.
        assert_eq!(extract_id(r#"{"id":42}"#), "42");
        assert_eq!(extract_id(r#"{"id":"abc"}"#), "\"abc\"");
        assert_eq!(extract_id(r#"{"id":null}"#), "null");
        assert_eq!(extract_id(r#"{"id":{"x":1}}"#), "{\"x\":1}");
        assert_eq!(extract_id(r#"{"method":"ping"}"#), "null");
        assert_eq!(extract_id(r#"{"a":{"id":7}}"#), "null");
        assert_eq!(extract_id(""), "null");
        assert_eq!(extract_id("not json"), "null");

        assert_eq!(
            extract_method(r#"{"method":"tools/list"}"#).as_deref(),
            Some("tools/list")
        );
        assert_eq!(extract_method(r#"{"method":42}"#), None);
        assert_eq!(extract_method(r#"{"method":null}"#), None);
        assert_eq!(extract_method(r#"{"id":1}"#), None);
        assert_eq!(
            extract_method(r#"{"method":"a\"b"}"#).as_deref(),
            Some("a\\\"b")
        );
        assert_eq!(extract_method(""), None);
    }

    #[test]
    fn top_level_raw_and_range_pins() {
        // Direct pins (cycle 867): the raw-value extractor
        // behind id/method/cursor extraction had no direct
        // tests (only composed handler coverage). The range
        // is the value's slice; raw trims trailing space
        // only and preserves quotes/structure verbatim.
        assert_eq!(top_level_value_range(r#"{"id":42}"#, "id"), Some((6, 8)));
        assert_eq!(top_level_raw(r#"{"id":42}"#, "id").as_deref(), Some("42"));
        assert_eq!(top_level_raw(r#"{"id":"abc"}"#, "id").as_deref(), Some("\"abc\""));
        assert_eq!(top_level_raw(r#"{"id": 42 }"#, "id").as_deref(), Some("42"));
        assert_eq!(top_level_raw(r#"{"id":null}"#, "id").as_deref(), Some("null"));
        assert_eq!(
            top_level_raw(r#"{"id":{"x":1}}"#, "id").as_deref(),
            Some("{\"x\":1}")
        );
        assert_eq!(top_level_raw(r#"{"id":[1,2]}"#, "id").as_deref(), Some("[1,2]"));
        assert_eq!(
            top_level_raw(r#"{"id":"a,b{c}"}"#, "id").as_deref(),
            Some("\"a,b{c}\"")
        );
        assert_eq!(
            top_level_raw(r#"{"id":"a\"b"}"#, "id").as_deref(),
            Some("\"a\\\"b\"")
        );
        assert_eq!(top_level_raw(r#"{"x":1}"#, "id"), None);
        assert_eq!(top_level_raw(r#"{"a":{"id":42}}"#, "id"), None);
        assert_eq!(top_level_raw("", "id"), None);
        assert_eq!(top_level_value_range(r#"{"id":42}"#, "method"), None);
    }

    #[test]
    fn scan_value_end_pins() {
        // Direct pins (cycle 833): the value-end scanner had
        // no direct tests (only composed coverage through
        // top_level_value_range). It returns the exclusive
        // end of the JSON value starting at v: after a
        // depth-0 string's closing quote, at a depth-0
        // comma, or at a depth-0 closer; end of line when
        // unterminated.
        let cases: &[(&str, usize, usize)] = &[
            (r#"{"a":123,"b":2}"#, 5, 8),
            (r#"{"a":123}"#, 5, 8),
            (r#"{"a":"xy","b":2}"#, 5, 9),
            (r#"{"a":{"b":1},"c":2}"#, 5, 12),
            (r#"{"a":[1,2,3],"b":2}"#, 5, 12),
            (r#"{"a":"x\"y","b":2}"#, 5, 11),
            (r#"{"a":"}{","b":2}"#, 5, 9),
            (r#"{"a":"xy"#, 5, 8),
            (r#"{"a":1}"#, 7, 7),
            ("123", 0, 3),
            (r#"{"a":true,"b":1}"#, 5, 9),
            (r#"{"a":[[1],[2]],"b":1}"#, 5, 14),
            (r#"{"a":]}"#, 5, 5),
            (r#"{"a":1,"b":"z"}"#, 11, 14),
        ];
        for (line, v, want) in cases {
            assert_eq!(scan_value_end(line, *v), *want, "line={line:?} v={v}");
        }
    }

    #[test]
    fn mcp_line_mutation_never_panics() {
        // MCP line-handler mutation net (cycle 611):
        // structure-aware generated JSON-RPC lines
        // (valid envelopes, truncations at char
        // boundaries, token soup, batch arrays,
        // notification-shaped requests) must never
        // panic the hand-rolled scanner, and every
        // answered response must keep the JSON-RPC
        // 2.0 envelope the spec requires (jsonrpc
        // member, id member, balanced object). Both
        // answered/error/success/silent paths must be
        // exercised. Deterministic seed.
        let dir = std::env::temp_dir().join(format!("ab-mcpfuzz-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let ids: &[&str] = &["1", "\"abc\"", "null", "-1", "1.5", "999999999999999999999", ""];
        let methods: &[&str] = &["initialize", "ping", "tools/list", "tools/call", "bogus", "", "tools/call "];
        let params_pool: &[&str] = &[
            "{}", "{\"cursor\":\"x\"}", "{\"cursor\":null}",
            "{\"name\":\"autobuild_list\",\"arguments\":{}}",
            "{\"name\":\"autobuild_list\",\"arguments\":{\"path\":\"sub\"}}",
            "{\"name\":\"bogus_tool\",\"arguments\":{}}",
            "{\"name\":\"autobuild_read\",\"arguments\":{\"path\":123}}",
            "{\"name\":\"autobuild_shell\",\"arguments\":{\"command\":\"echo hi\"}}",
            "[]", "null", "42", "\"str\"",
            "{\"name\":\"autobuild_list\",\"arguments\":{\"inum\":\"x\"}}",
            "{\"protocolVersion\":\"1999-01-01\"}",
            "{\"name\":\"autobuild_write\",\"arguments\":{\"path\":\"a.txt\",\"content\":\"z\"}}",
        ];
        let soup: &[&str] = &[
            "{", "}", "[", "]", "\"method\"", ":", "tools/list", "🎉", "\u{1}",
            "\"id\"", "null", ",", "\"unterminated", "🎉🎉",
        ];
        let mut state: u64 = 0xD1B5_4A32_D192_ED03;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut answered = 0usize;
        let mut errors = 0usize;
        let mut successes = 0usize;
        let mut silent = 0usize;
        for _ in 0..2000 {
            let id = ids[(next() as usize) % ids.len()];
            let method = methods[(next() as usize) % methods.len()];
            let params = params_pool[(next() as usize) % params_pool.len()];
            let id_part = if id.is_empty() {
                String::new()
            } else {
                format!("\"id\":{id},")
            };
            let mut line = format!(
                "{{\"jsonrpc\":\"2.0\",{id_part}\"method\":\"{method}\",\"params\":{params}}}"
            );
            match next() % 4 {
                1 => {
                    // Truncate at a char boundary.
                    let bounds: Vec<usize> = line.char_indices().map(|(i, _)| i).collect();
                    let cut = bounds[(next() as usize) % bounds.len()];
                    line.truncate(cut);
                }
                2 => {
                    line.push_str(["xyz", "}", "\"unterminated", " 🎉"][(next() as usize) % 4]);
                }
                3 => {
                    let mut s = String::new();
                    for _ in 0..(1 + (next() % 8)) {
                        s.push_str(soup[(next() as usize) % soup.len()]);
                    }
                    line = s;
                }
                _ => {}
            }
            if next() % 16 == 0 {
                line = format!("[{line}]");
            }
            match handle_line_with_config(&line, &cfg) {
                Some(r) => {
                    answered += 1;
                    assert!(
                        r.starts_with("{\"jsonrpc\":\"2.0\",\"id\":") && r.ends_with('}'),
                        "response envelope broken for input {line:?}: {r}"
                    );
                    if r.contains("\"error\"") {
                        errors += 1;
                    } else {
                        successes += 1;
                    }
                }
                None => silent += 1,
            }
        }
        assert!(answered > 500, "mutation corpus barely answered: {answered}");
        assert!(errors > 100, "mutation corpus barely exercised errors: {errors}");
        assert!(successes > 50, "mutation corpus barely exercised success: {successes}");
        assert!(silent > 20, "mutation corpus barely exercised silence: {silent}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_call_name_and_arguments_ignore_quoted_fakes() {
        // extract_named_string/extract_arguments substring-searched
        // for "name"/"arguments": a quoted fake inside an earlier
        // string value (or arguments serialized before name) could
        // misroute the tool call (read executed as write, wrong
        // file read). Extraction must be scoped to params' own keys.
        let dir = std::env::temp_dir().join(format!("ab-mcpfake-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello world\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        // arguments object serialized BEFORE name, carrying its
        // own nested "name" key (valid JSON, unescaped).
        let line = r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"arguments":{"name":"autobuild_write","path":"a.txt"},"name":"autobuild_read"}}"#;
        let r = handle_line_with_config(line, &cfg).unwrap();
        // Routing still lands on read (the error names
        // autobuild_read, not a write gate); closed-schema
        // enforcement (cycle 413) then rejects the stray nested
        // `name` argument instead of executing the read.
        assert!(r.contains("unknown arg: name"), "misrouted away from read: {r}");
        assert!(r.contains("autobuild_read takes"), "write-gated instead of read: {r}");
        assert!(r.contains("\"isError\":true"), "{r}");
        // Nested "arguments" object before the real one.
        let line = r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"meta":{"arguments":{"path":"evil.txt"}},"name":"autobuild_read","arguments":{"path":"a.txt"}}}"#;
        let r = handle_line_with_config(line, &cfg).unwrap();
        assert!(r.contains("hello world"), "fake arguments won: {r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_call_tolerates_multibyte_whitespace_after_colons() {
        // Whitespace skipping advanced byte-wise (j += 1):
        // NBSP (2 bytes, is_whitespace) after a colon landed
        // mid-char and panicked the next slice. Tool-call
        // lines are untrusted stdin - must never panic.
        let dir = std::env::temp_dir().join(format!("ab-mcpnbsp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello world\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let line = "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{\"name\":\u{a0}\"autobuild_read\",\"arguments\":{\"path\":\u{a0}\"a.txt\"}}}";
        let r = handle_line_with_config(line, &cfg).unwrap();
        assert!(r.contains("hello world"), "NBSP-separated call failed: {r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_escape_differential_fuzz() {
        // json_escape encoder differential net (cycle 702):
        // the shared JSON string encoder for session
        // persistence and MCP output escapes quote,
        // backslash, LF, CR, TAB by name and every other
        // control char (<0x20) as lowercase 4-digit unicode
        // escapes; DEL and all non-ASCII pass through raw.
        // Generated strings (every control char, boundary
        // chars 0x1F/0x20/0x7F, quotes/backslashes, astral
        // planes, randomized byte soup as chars) are checked
        // against a spec oracle. The matching decoder
        // round-trip lives with the decoder net in agent
        // tests (parse_json_string is agent-private).
        fn escape_ref(s: &str) -> String {
            let mut out = String::new();
            for c in s.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if (c as u32) < 0x20 => {
                        out.push_str(&format!("\\u{:04x}", c as u32))
                    }
                    c => out.push(c),
                }
            }
            out
        }
        let mut cases: Vec<String> = Vec::new();
        // Every C0 control char individually and combined.
        for cp in 0u32..0x20 {
            cases.push(char::from_u32(cp).unwrap().to_string());
        }
        cases.push((0u32..0x20).filter_map(char::from_u32).collect());
        cases.push(" ".to_string());
        cases.push("\u{7f}".to_string());
        cases.push("\"".to_string());
        cases.push("\\".to_string());
        cases.push("\\\"".to_string());
        cases.push("plain ascii text 123 !@#".to_string());
        cases.push("héllo wörld — ünïcode ✓".to_string());
        cases.push("𝄞𝕳𝖊𝖑𝖑𝖔 astral".to_string());
        cases.push("\u{2028}\u{2029}\u{feff}".to_string());
        let mut state: u64 = 0x6a73_6f6e_5f65_7363;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for _ in 0..1500 {
            let n = (next() % 40) as usize;
            let mut s = String::new();
            for _ in 0..n {
                let cp = match next() % 6 {
                    0 => (next() % 0x20) as u32,
                    1 => 0x20 + (next() % 0x5f) as u32,
                    2 => (next() % 0x3000) as u32,
                    3 => 0x1F300 + (next() % 0x300) as u32,
                    4 => [0x22u32, 0x5c, 0x0a, 0x0d, 0x09][(next() % 5) as usize],
                    _ => 0x7f + (next() % 0x80) as u32,
                };
                if let Some(c) = char::from_u32(cp) {
                    if !(0xD800..=0xDFFF).contains(&cp) {
                        s.push(c);
                    }
                }
            }
            cases.push(s);
        }
        let mut compared = 0usize;
        for s in &cases {
            let got = json_escape(s);
            assert_eq!(got, escape_ref(s), "escape {s:?}");
            compared += 1;
        }
        assert!(compared >= 1500, "barely compared: {compared}");
        // Pinned exact boundary outputs.
        assert_eq!(json_escape("\u{1f}"), "\\u001f");
        assert_eq!(json_escape("\u{0}"), "\\u0000");
        assert_eq!(json_escape("\u{b}"), "\\u000b");
        assert_eq!(json_escape("\u{c}"), "\\u000c");
        assert_eq!(json_escape(" "), " ");
        assert_eq!(json_escape("\u{7f}"), "\u{7f}");
        assert_eq!(json_escape(""), "");
    }

    #[test]
    fn extract_arguments_and_gating_differential_fuzz() {
        // Arguments-extraction/gating differential net
        // (cycle 692): extract_arguments scopes to params'
        // own "arguments" object (balanced range, must start
        // with '{', else "{}") so nested/quoted fakes cannot
        // hijack the call; call_tool gates mutations on
        // auto_approve and shell on allow_shell with exact
        // denial texts. Generated request lines are
        // cross-checked against a char-level reference
        // scanner, and gating outcomes are pinned per tool
        // and config combination end-to-end.
        fn scan_end_ref(line: &str, v: usize) -> usize {
            let idxs: Vec<(usize, char)> = line.char_indices().collect();
            let start_pos = idxs.iter().position(|(b, _)| *b == v).unwrap_or(idxs.len());
            let mut depth: i32 = 0;
            let mut in_str = false;
            let mut esc = false;
            let mut pos = start_pos;
            while pos < idxs.len() {
                let (i, c) = idxs[pos];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                        if depth == 0 {
                            return i + c.len_utf8();
                        }
                    }
                } else {
                    match c {
                        '"' => in_str = true,
                        '{' | '[' => depth += 1,
                        '}' | ']' => {
                            if depth == 0 {
                                return i;
                            }
                            depth -= 1;
                        }
                        ',' if depth == 0 => return i,
                        _ => {}
                    }
                }
                pos += 1;
            }
            line.len()
        }
        fn range_ref(line: &str, key: &str) -> Option<(usize, usize)> {
            let idxs: Vec<(usize, char)> = line.char_indices().collect();
            let mut depth: i32 = 0;
            let mut in_str = false;
            let mut esc = false;
            let mut str_start = 0usize;
            let mut pos = 0usize;
            while pos < idxs.len() {
                let (i, c) = idxs[pos];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                        if depth == 1 && &line[str_start + 1..i] == key {
                            let mut j = pos + 1;
                            while j < idxs.len() && idxs[j].1.is_whitespace() {
                                j += 1;
                            }
                            if j < idxs.len() && idxs[j].1 == ':' {
                                j += 1;
                                while j < idxs.len() && idxs[j].1.is_whitespace() {
                                    j += 1;
                                }
                                if j >= idxs.len() {
                                    return None;
                                }
                                let v = idxs[j].0;
                                if idxs[j].1 == '"' {
                                    let mut k = j + 1;
                                    let mut e2 = false;
                                    while k < idxs.len() {
                                        let ch = idxs[k].1;
                                        if e2 {
                                            e2 = false;
                                        } else if ch == '\\' {
                                            e2 = true;
                                        } else if ch == '"' {
                                            return Some((v, idxs[k].0 + ch.len_utf8()));
                                        }
                                        k += 1;
                                    }
                                    return None;
                                }
                                return Some((v, scan_end_ref(line, v)));
                            }
                        }
                    }
                    pos += 1;
                    continue;
                }
                match c {
                    '"' => {
                        in_str = true;
                        str_start = i;
                    }
                    '{' | '[' => depth += 1,
                    '}' | ']' => depth -= 1,
                    _ => {}
                }
                pos += 1;
            }
            None
        }
        fn args_ref(line: &str) -> String {
            let scope: &str = match range_ref(line, "params") {
                Some((s, e)) => &line[s..e],
                None => line,
            };
            match range_ref(scope, "arguments") {
                Some((s, e)) if scope[s..e].starts_with('{') => scope[s..e].to_string(),
                _ => "{}".to_string(),
            }
        }
        let mut state: u64 = 0x6578_7472_6172_6773;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let argvals = [
            "{\"path\":\"a.txt\"}",
            "{\"x\":[1,{\"y\":2}]}",
            "\"str{}ing\"",
            "42",
            "[{\"arguments\":{\"fake\":1}}]",
            "null",
            "{\"arguments\":{\"nested\":true}}",
            "{\"s\":\"brace } in string\"}",
        ];
        let mut compared = 0usize;
        for _ in 0..2000 {
            let av = argvals[(next() as usize) % argvals.len()];
            let line = match next() % 5 {
                0 => format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"autobuild_list\",\"arguments\":{av}}}}}"
                ),
                1 => format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"arguments\":{av}}}"
                ),
                2 => format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":\"{av}\"}}"
                ),
                3 => format!(
                    "{{\"arguments\":{{\"fake\":0}},\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"arguments\":{av}}}}}"
                ),
                _ => format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"arguments\":{av},\"arguments\":{{\"second\":1}}}}}}"
                ),
            };
            assert_eq!(extract_arguments(&line), args_ref(&line), "line={line:?}");
            compared += 1;
        }
        assert!(compared >= 2000);
        // Gating end-to-end with well-formed minimal args.
        let dir = std::env::temp_dir().join(format!("ab-mcpgate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let call = |tool: &str, args: &str, id: u32| {
            format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":\"{tool}\",\"arguments\":{args}}}}}"
            )
        };
        let run = |line: &str, auto: bool, shell: bool, dir: &std::path::Path| {
            let mut cfg = crate::config::Config::default();
            cfg.workspace = dir.to_path_buf();
            cfg.auto_approve = auto;
            cfg.allow_shell = shell;
            handle_line_with_config(line, &cfg).unwrap_or_default()
        };
        // Denied without gates (exact denial texts).
        let r = run(&call("autobuild_write", "{\"path\":\"b.txt\",\"content\":\"x\"}", 1), false, false, &dir);
        assert!(r.contains("denied: write requires approval (launch mcp-serve with auto_approve config)"), "{r}");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(!dir.join("b.txt").exists());
        let r = run(&call("autobuild_append", "{\"path\":\"a.txt\",\"content\":\"x\"}", 2), false, false, &dir);
        assert!(r.contains("denied: append requires approval (launch mcp-serve with auto_approve config)"), "{r}");
        let r = run(&call("autobuild_edit", "{\"path\":\"a.txt\",\"find\":\"hello\",\"replace\":\"bye\"}", 3), false, false, &dir);
        assert!(r.contains("denied: edit requires approval (launch mcp-serve with auto_approve config)"), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "hello\n");
        let r = run(&call("autobuild_run", "{\"command\":\"true\"}", 4), true, false, &dir);
        assert!(r.contains("denied: shell is opt-in (launch mcp-serve with allow_shell config)"), "{r}");
        // Reads are never gated.
        let r = run(&call("autobuild_list", "{}", 5), false, false, &dir);
        assert!(r.contains("\"isError\":false"), "{r}");
        let r = run(&call("autobuild_stat", "{\"path\":\"a.txt\"}", 6), false, false, &dir);
        assert!(r.contains("\"isError\":false"), "{r}");
        // Allowed paths execute.
        let r = run(&call("autobuild_write", "{\"path\":\"b.txt\",\"content\":\"x\"}", 7), true, false, &dir);
        assert!(r.contains("\"isError\":false"), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "x");
        let r = run(&call("autobuild_run", "{\"command\":\"true\"}", 8), false, true, &dir);
        assert!(r.contains("\"isError\":false"), "{r}");
        // Unknown argument key rejects before gating/execution.
        let r = run(&call("autobuild_write", "{\"path\":\"b.txt\",\"content\":\"x\",\"bogus\":1}", 9), true, false, &dir);
        assert!(r.contains("unknown arg: bogus"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn handle_line_differential_fuzz() {
        // MCP line-handler exactness net (cycle 690): the
        // cycle-611 mutation net proved envelope invariants;
        // exact classification and response bytes (batch,
        // parse/missing-method errors, notification silence,
        // initialize version negotiation, ping, tools/list
        // cursor refusal, unknown method/tool errors) are
        // cross-checked against a reference restatement over
        // generated request lines.
        fn scan_end_ref(line: &str, v: usize) -> usize {
            let idxs: Vec<(usize, char)> = line.char_indices().collect();
            let start_pos = idxs.iter().position(|(b, _)| *b == v).unwrap_or(idxs.len());
            let mut depth: i32 = 0;
            let mut in_str = false;
            let mut esc = false;
            let mut pos = start_pos;
            while pos < idxs.len() {
                let (i, c) = idxs[pos];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                        if depth == 0 {
                            return i + c.len_utf8();
                        }
                    }
                } else {
                    match c {
                        '"' => in_str = true,
                        '{' | '[' => depth += 1,
                        '}' | ']' => {
                            if depth == 0 {
                                return i;
                            }
                            depth -= 1;
                        }
                        ',' if depth == 0 => return i,
                        _ => {}
                    }
                }
                pos += 1;
            }
            line.len()
        }
        fn range_ref(line: &str, key: &str) -> Option<(usize, usize)> {
            let idxs: Vec<(usize, char)> = line.char_indices().collect();
            let mut depth: i32 = 0;
            let mut in_str = false;
            let mut esc = false;
            let mut str_start = 0usize;
            let mut pos = 0usize;
            while pos < idxs.len() {
                let (i, c) = idxs[pos];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                        if depth == 1 && &line[str_start + 1..i] == key {
                            let mut j = pos + 1;
                            while j < idxs.len() && idxs[j].1.is_whitespace() {
                                j += 1;
                            }
                            if j < idxs.len() && idxs[j].1 == ':' {
                                j += 1;
                                while j < idxs.len() && idxs[j].1.is_whitespace() {
                                    j += 1;
                                }
                                if j >= idxs.len() {
                                    return None;
                                }
                                let v = idxs[j].0;
                                if idxs[j].1 == '"' {
                                    let mut k = j + 1;
                                    let mut e2 = false;
                                    while k < idxs.len() {
                                        let ch = idxs[k].1;
                                        if e2 {
                                            e2 = false;
                                        } else if ch == '\\' {
                                            e2 = true;
                                        } else if ch == '"' {
                                            return Some((v, idxs[k].0 + ch.len_utf8()));
                                        }
                                        k += 1;
                                    }
                                    return None;
                                }
                                return Some((v, scan_end_ref(line, v)));
                            }
                        }
                    }
                    pos += 1;
                    continue;
                }
                match c {
                    '"' => {
                        in_str = true;
                        str_start = i;
                    }
                    '{' | '[' => depth += 1,
                    '}' | ']' => depth -= 1,
                    _ => {}
                }
                pos += 1;
            }
            None
        }
        fn raw_ref(line: &str, key: &str) -> Option<String> {
            let (s, e) = range_ref(line, key)?;
            let tok = line[s..e].trim_end().to_string();
            if tok.is_empty() {
                None
            } else {
                Some(tok)
            }
        }
        fn id_ref(line: &str) -> String {
            raw_ref(line, "id").unwrap_or_else(|| "null".to_string())
        }
        fn method_ref(line: &str) -> Option<String> {
            let tok = raw_ref(line, "method")?;
            let inner = tok.strip_prefix('"')?.strip_suffix('"')?;
            Some(inner.to_string())
        }
        fn named_ref(line: &str, key: &str) -> Option<String> {
            let scope: &str = match range_ref(line, "params") {
                Some((s, e)) => &line[s..e],
                None => line,
            };
            let tok = raw_ref(scope, key)?;
            let inner = tok.strip_prefix('"')?.strip_suffix('"')?;
            let mut out = String::new();
            let mut chars = inner.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => out.push(chars.next().unwrap_or('\\')),
                    c => out.push(c),
                }
            }
            Some(out)
        }
        fn esc_ref(s: &str) -> String {
            let mut out = String::new();
            for c in s.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out
        }
        fn handle_ref(line: &str) -> Option<String> {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            if trimmed.starts_with('[') {
                return Some(r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"invalid request: batch payloads are not supported; send one JSON-RPC object per line"}}"#.to_string());
            }
            let method = match method_ref(line) {
                Some(m) => m,
                None => {
                    if trimmed.starts_with('{') {
                        let id = id_ref(line);
                        return Some(format!(
                            r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32600,"message":"invalid request: missing method"}}}}"#
                        ));
                    }
                    return Some(r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error: not a JSON-RPC request object"}}"#.to_string());
                }
            };
            if raw_ref(line, "id").is_none() {
                return None;
            }
            let id = id_ref(line);
            let result = match method.as_str() {
                "initialize" => {
                    let requested = named_ref(line, "protocolVersion")
                        .map(|v| v.trim().to_string())
                        .filter(|v| !v.is_empty() && v.len() <= 64);
                    let version = match requested.as_deref() {
                        Some(v @ ("2025-06-18" | "2024-11-05")) => v.to_string(),
                        Some(_) => "2025-06-18".to_string(),
                        None => "2024-11-05".to_string(),
                    };
                    format!(
                        r#"{{"protocolVersion":"{}","capabilities":{{"tools":{{}}}},"serverInfo":{{"name":"Autobuild","title":"Autobuild","version":"{}"}},"instructions":"Workspace-scoped coding tools; paths are workspace-relative. Write/edit/append require the server auto_approve config; shell requires allow_shell config."}}"#,
                        esc_ref(&version),
                        crate::theme::VERSION
                    )
                }
                "ping" => "{}".to_string(),
                "tools/list" => {
                    let scope: &str = match range_ref(line, "params") {
                        Some((s, e)) => &line[s..e],
                        None => line,
                    };
                    if let Some(raw) = raw_ref(scope, "cursor") {
                        if raw != "null" {
                            return Some(format!(
                                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32602,"message":"invalid cursor: this server does not paginate tools/list"}}}}"#
                            ));
                        }
                    }
                    format!("{{\"tools\":{}}}", tools_list_json())
                }
                "tools/call" => {
                    let tool_name = named_ref(line, "name").unwrap_or_default();
                    if !KNOWN_TOOLS.contains(&tool_name.as_str()) {
                        return Some(format!(
                            r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32602,"message":"unknown tool: {}"}}}}"#,
                            esc_ref(&tool_name)
                        ));
                    }
                    return None; // execution paths are out of scope here
                }
                other => {
                    return Some(format!(
                        r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"method not found: {}"}}}}"#,
                        esc_ref(other)
                    ));
                }
            };
            Some(format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#))
        }
        let dir = std::env::temp_dir().join(format!("ab-mcphandle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let mut state: u64 = 0x6d63_7068_616e_646c;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let ids = ["1", "\"abc\"", "null", "0", "-3", "1.5", "{\"x\":1}", "[1,2]"];
        let methods = ["ping", "initialize", "tools/list", "bogus", "pin\\u0067", "tools/call"];
        let params_variants = [
            "",
            ",\"params\":{}",
            ",\"params\":{\"protocolVersion\":\"2025-06-18\"}",
            ",\"params\":{\"protocolVersion\":\"1999-01-01\"}",
            ",\"params\":{\"protocolVersion\":\"\"}",
            ",\"params\":{\"cursor\":\"abc\"}",
            ",\"params\":{\"cursor\":null}",
            ",\"params\":{\"name\":\"nope\"}",
            ",\"params\":{\"arguments\":{\"name\":\"autobuild_list\"}}",
        ];
        let mut compared = 0usize;
        let mut skipped_exec = 0usize;
        for _ in 0..2000 {
            let kind = next() % 5;
            let line = match kind {
                0 => String::new(),
                1 => format!("[{}]", next() % 100),
                2 => ["hello", "123", "\"str\"", "{", "{}"].to_vec()[(next() as usize) % 5].to_string(),
                3 => {
                    let method = methods[(next() as usize) % methods.len()];
                    let idpart = ["id", "idx"][(next() as usize) % 2];
                    let idval = ids[(next() as usize) % ids.len()];
                    if next() % 4 == 0 {
                        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\"{}}}", params_variants[(next() as usize) % params_variants.len()])
                    } else {
                        format!(
                            "{{\"jsonrpc\":\"2.0\",\"{}\":{idval},\"method\":\"{method}\"{}}}",
                            idpart,
                            params_variants[(next() as usize) % params_variants.len()]
                        )
                    }
                }
                _ => {
                    let idval = ids[(next() as usize) % ids.len()];
                    format!("{{\"jsonrpc\":\"2.0\",\"id\":{idval},\"params\":{{\"id\":99,\"method\":\"bogus\"}}}}")
                }
            };
            let want = handle_ref(&line);
            // Execution paths (known tool) are out of scope:
            // handle_ref returns None there as a skip marker,
            // distinguished by recomputing the tool name.
            let is_exec = line.contains("\"tools/call\"")
                && named_ref(&line, "name")
                    .map(|n| KNOWN_TOOLS.contains(&n.as_str()))
                    .unwrap_or(false)
                && raw_ref(&line, "id").is_some();
            if is_exec {
                skipped_exec += 1;
                continue;
            }
            let got = handle_line_with_config(&line, &cfg);
            assert_eq!(got, want, "line={line:?}");
            compared += 1;
        }
        assert!(compared > 1200, "barely compared: {compared}");
        let _ = skipped_exec;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_id_and_method_ignore_nested_and_quoted_keys() {
        // extract_id/extract_method substring-searched the whole
        // line: a nested params.id (or "id" inside a string value)
        // appearing before the top-level key was mistaken for it,
        // misattributing the JSON-RPC response id/method.
        let line = r#"{"jsonrpc":"2.0","params":{"id":99,"note":"x"},"id":7,"method":"ping"}"#;
        let r = handle_line(line).unwrap();
        assert!(r.contains("\"id\":7"), "nested id won: {r}");
        assert!(!r.contains("99"), "nested id leaked: {r}");

        let line = r#"{"jsonrpc":"2.0","params":{"note":"see \"id\": 42 here"},"id":"abc","method":"ping"}"#;
        let r = handle_line(line).unwrap();
        assert!(r.contains("\"id\":\"abc\""), "quoted fake id won: {r}");

        let line = r#"{"jsonrpc":"2.0","params":{"method":"bogus"},"method":"ping","id":3}"#;
        let r = handle_line(line).unwrap();
        assert!(r.contains("\"id\":3"), "id lost: {r}");
        assert!(!r.contains("method not found"), "nested method won: {r}");
    }

    #[test]
    fn serve_io_traced_matches_untraced_responses() {
        // Trace mode (AUTOBUILD_MCP_TRACE) must not change the
        // wire protocol: stdout responses are byte-identical
        // traced vs untraced; only stderr gains operator lines.
        let dir = std::env::temp_dir().join(format!("ab-mcptrace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"t\",\"version\":\"1\"}}}\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n",
        );
        let mut in1 = std::io::Cursor::new(input.as_bytes());
        let mut out1: Vec<u8> = Vec::new();
        serve_io(&mut in1, &mut out1, &cfg);
        let mut in2 = std::io::Cursor::new(input.as_bytes());
        let mut out2: Vec<u8> = Vec::new();
        serve_io_traced(&mut in2, &mut out2, &cfg, true);
        assert_eq!(out1, out2, "traced responses diverged from untraced");
        assert!(String::from_utf8_lossy(&out2).contains("Autobuild"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serve_io_survives_broken_pipe() {
        // serve() used println! (panics on EPIPE): a client that
        // disconnects mid-response (normal MCP shutdown) crashed
        // the server with a panic instead of exiting cleanly.
        use std::io::Cursor;
        struct BrokenWriter;
        impl std::io::Write for BrokenWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut input = Cursor::new(b"{\"id\":1,\"method\":\"tools/list\"}\n".to_vec());
        let mut sink = BrokenWriter;
        let cfg = crate::config::Config::default();
        serve_io(&mut input, &mut sink, &cfg); // must return, not panic
        // Healthy writer receives the response normally.
        let mut input = Cursor::new(b"{\"id\":1,\"method\":\"tools/list\"}\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        serve_io(&mut input, &mut out, &cfg);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("autobuild_list"), "response lost: {text}");
    }

    #[test]
    fn read_bounded_line_differential_fuzz() {
        // Bounded line-reader differential net (cycle 691):
        // read_bounded_line (cap retained bytes, over-cap
        // lines consumed through their newline and reported
        // TooLong with resync, CRLF pop only on terminated
        // lines, invalid UTF-8 rejected, EOF final line
        // returned verbatim) was spot-checked on a few
        // shapes. Generated byte streams (exact-cap lines,
        // over-cap lines, invalid UTF-8 in-band and
        // over-cap, CRLF endings, unterminated tails,
        // empty lines) are drained read-by-read against a
        // reference model of the documented semantics.
        #[derive(PartialEq, Debug)]
        enum Resolved {
            Line(String),
            TooLong,
            InvalidUtf8,
            Eof,
        }
        fn classify(r: &LineRead) -> Resolved {
            match r {
                LineRead::Line(s) => Resolved::Line(s.clone()),
                LineRead::TooLong => Resolved::TooLong,
                LineRead::InvalidUtf8 => Resolved::InvalidUtf8,
                LineRead::Eof => Resolved::Eof,
            }
        }
        fn read_ref(data: &[u8], pos: &mut usize, cap: usize) -> Resolved {
            let mut buf: Vec<u8> = Vec::new();
            let mut overflow = false;
            loop {
                if *pos >= data.len() {
                    if overflow {
                        return Resolved::TooLong;
                    }
                    if buf.is_empty() {
                        return Resolved::Eof;
                    }
                    return match String::from_utf8(buf) {
                        Ok(t) => Resolved::Line(t),
                        Err(_) => Resolved::InvalidUtf8,
                    };
                }
                match data[*pos..].iter().position(|b| *b == b'\n') {
                    Some(off) => {
                        let seg = &data[*pos..*pos + off];
                        if !overflow {
                            if buf.len() + seg.len() > cap {
                                overflow = true;
                            } else {
                                buf.extend_from_slice(seg);
                            }
                        }
                        *pos += off + 1;
                        if overflow {
                            return Resolved::TooLong;
                        }
                        let mut text = match String::from_utf8(buf) {
                            Ok(t) => t,
                            Err(_) => return Resolved::InvalidUtf8,
                        };
                        if text.ends_with('\r') {
                            text.pop();
                        }
                        return Resolved::Line(text);
                    }
                    None => {
                        let seg = &data[*pos..];
                        if !overflow {
                            if buf.len() + seg.len() > cap {
                                overflow = true;
                                buf.clear();
                            } else {
                                buf.extend_from_slice(seg);
                            }
                        }
                        *pos = data.len();
                    }
                }
            }
        }
        let mut state: u64 = 0x7265_6164_6c69_6e65;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let caps = [0usize, 1, 4, 16, 100];
        let mut total_reads = 0usize;
        for _ in 0..600 {
            // Build a byte stream of 0-6 lines.
            let mut data: Vec<u8> = Vec::new();
            let nlines = (next() % 7) as usize;
            for _ in 0..nlines {
                let kind = next() % 6;
                let line: Vec<u8> = match kind {
                    0 => vec![b'a'; (next() % 40) as usize],
                    1 => vec![0xffu8; (next() % 20) as usize + 1],
                    2 => "héllo".repeat((next() % 8) as usize).into_bytes(),
                    3 => Vec::new(),
                    4 => vec![b'x'; (next() % 200) as usize],
                    _ => b"with\rcr".to_vec(),
                };
                data.extend_from_slice(&line);
                match next() % 4 {
                    0 => data.push(b'\n'),
                    1 => {
                        data.push(b'\r');
                        data.push(b'\n');
                    }
                    2 => {}
                    _ => data.push(b'\n'),
                }
            }
            let cap = caps[(next() as usize) % caps.len()];
            let mut cur = std::io::Cursor::new(data.clone());
            let mut pos = 0usize;
            for _ in 0..12 {
                let got = classify(&read_bounded_line(&mut cur, cap).unwrap());
                let want = read_ref(&data, &mut pos, cap);
                assert_eq!(got, want, "cap={cap} data={data:?}");
                total_reads += 1;
                if matches!(got, Resolved::Eof) {
                    break;
                }
            }
        }
        assert!(total_reads > 1500, "barely reads: {total_reads}");
        // Pinned edges: EOF line keeps trailing CR; CRLF pops it.
        let mut cur = std::io::Cursor::new(b"abc\r".to_vec());
        assert!(matches!(read_bounded_line(&mut cur, 16).unwrap(), LineRead::Line(ref s) if s == "abc\r"));
        let mut cur = std::io::Cursor::new(b"abc\r\n".to_vec());
        assert!(matches!(read_bounded_line(&mut cur, 16).unwrap(), LineRead::Line(ref s) if s == "abc"));
        let mut cur = std::io::Cursor::new(b"\n".to_vec());
        assert!(matches!(read_bounded_line(&mut cur, 0).unwrap(), LineRead::Line(ref s) if s.is_empty()));
    }

    #[test]
    fn bounded_line_reader_caps_and_resyncs() {
        // An over-cap line must be rejected WITHOUT allocating it
        // whole, and the reader must resync at the next newline so
        // subsequent requests still parse.
        use std::io::Cursor;
        let mut cur = Cursor::new(b"abc\ndef\n".to_vec());
        assert!(matches!(
            read_bounded_line(&mut cur, 16).unwrap(),
            LineRead::Line(ref s) if s == "abc"
        ));
        assert!(matches!(
            read_bounded_line(&mut cur, 16).unwrap(),
            LineRead::Line(ref s) if s == "def"
        ));
        assert!(matches!(read_bounded_line(&mut cur, 16).unwrap(), LineRead::Eof));

        let mut cur = Cursor::new(format!("{}\nnext\n", "x".repeat(100)).into_bytes());
        assert!(matches!(
            read_bounded_line(&mut cur, 16).unwrap(),
            LineRead::TooLong
        ));
        assert!(matches!(
            read_bounded_line(&mut cur, 16).unwrap(),
            LineRead::Line(ref s) if s == "next"
        ));
        // Exactly cap-many content bytes is accepted.
        let mut cur = Cursor::new(b"0123456789abcdef\n".to_vec());
        assert!(matches!(
            read_bounded_line(&mut cur, 16).unwrap(),
            LineRead::Line(ref s) if s == "0123456789abcdef"
        ));
    }

    #[test]
    fn batch_array_line_gets_invalid_request_error() {
        // A JSON-RPC batch (array) line was silently ignored:
        // extract_method finds no method, so no response ever
        // comes and a client awaiting it hangs. Answer with
        // -32600 (id null) like the parse-error paths.
        let r = handle_line(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#).unwrap();
        assert!(r.contains("\"code\":-32600"), "batch not refused:\n{r}");
        assert!(r.contains("\"id\":null"), "batch id must be null:\n{r}");
        let r = handle_line(r#"  [{"id":1,"method":"ping"}]"#).unwrap();
        assert!(r.contains("\"code\":-32600"), "indented batch not refused:\n{r}");
        // Ordinary object lines unaffected.
        let r = handle_line(r#"{"id":1,"method":"ping"}"#).unwrap();
        assert!(r.contains("\"result\""), "object ping broken:\n{r}");
    }

    #[test]
    fn malformed_lines_get_parse_and_invalid_request_errors() {
        // Non-JSON garbage and methodless objects were silently
        // dropped (no method extractable -> no response, a
        // waiting client hangs). JSON-RPC: unparseable ->
        // -32700 id null; object without method -> -32600
        // preserving the id. Blank lines stay ignored.
        let r = handle_line("hello world").unwrap();
        assert!(r.contains("\"code\":-32700"), "garbage not refused:\n{r}");
        assert!(r.contains("\"id\":null"), "garbage id must be null:\n{r}");
        let r = handle_line("123").unwrap();
        assert!(r.contains("\"code\":-32700"), "scalar not refused:\n{r}");
        let r = handle_line(r#"{"id":7}"#).unwrap();
        assert!(r.contains("\"code\":-32600"), "methodless not refused:\n{r}");
        assert!(r.contains("\"id\":7"), "methodless id lost:\n{r}");
        assert!(handle_line("").is_none(), "empty line must stay ignored");
        assert!(handle_line("   ").is_none(), "blank line must stay ignored");
        let r = handle_line(r#"{"id":1,"method":"ping"}"#).unwrap();
        assert!(r.contains("\"result\""), "normal ping broken:\n{r}");
    }

    #[test]
    fn tools_list_rejects_unknown_cursor() {
        // Pagination spec: servers never issue cursors here
        // (single-page list), so any presented cursor is
        // invalid and MUST error -32602 instead of silently
        // returning page 1 again (a client loop hazard).
        let r = handle_line(r#"{"id":9,"method":"tools/list","params":{"cursor":"abc123"}}"#).unwrap();
        assert!(r.contains("\"code\":-32602"), "cursor not rejected:\n{r}");
        assert!(r.contains("invalid cursor"), "reason missing:\n{r}");
        // Absent and null cursors are the normal single-page flow.
        let r = handle_line(r#"{"id":9,"method":"tools/list","params":{}}"#).unwrap();
        assert!(r.contains("\"inputSchema\""), "no-cursor list broken:\n{r}");
        let r = handle_line(r#"{"id":9,"method":"tools/list","params":{"cursor":null}}"#).unwrap();
        assert!(r.contains("\"inputSchema\""), "null cursor broken:\n{r}");
    }

    #[test]
    fn tools_list_includes_input_schema_from_definitions() {
        let r = handle_line(r#"{"id":9,"method":"tools/list"}"#).unwrap();
        assert!(r.contains("\"inputSchema\""), "tools/list lacks inputSchema:\n{r}");
        assert_eq!(r.matches("\"name\":\"autobuild_").count(), 14, "{r}");
        assert!(r.contains("\"name\":\"autobuild_edit\""), "{r}");
        assert!(r.contains("\"name\":\"autobuild_append\""), "{r}");
        assert!(r.contains("\"name\":\"autobuild_stat\""), "{r}");
        // Single source of truth: the edit_file description update
        // (similar-lines errors) must propagate to MCP clients.
        assert!(r.contains("similar lines"), "description drift:\n{r}");
    }

    #[test]
    fn tools_list_includes_human_readable_titles() {
        // MCP spec (2025-06-18, server/tools): a Tool definition
        // includes an optional human-readable `title` for
        // display. Clients render titles in tool pickers;
        // without one they fall back to the raw autobuild_*
        // machine names. Every tool must carry one.
        let r = handle_line(r#"{"id":11,"method":"tools/list"}"#).unwrap();
        assert_eq!(r.matches("\"title\":\"").count(), 14, "missing titles:\n{r}");
        assert!(r.contains("\"title\":\"Append File\""), "{r}");
        assert!(r.contains("\"title\":\"Spawn Swarm\""), "{r}");
        assert!(r.contains("\"title\":\"Search Web\""), "{r}");
        assert!(r.contains("\"title\":\"Read File\""), "{r}");
        assert!(r.contains("\"title\":\"Stat File\""), "{r}");
        assert!(r.contains("\"title\":\"Run Shell Command\""), "{r}");
    }

    #[test]
    fn initialize_negotiates_protocol_version() {
        // MCP lifecycle spec: if the server supports the
        // requested protocol version it MUST respond with the
        // same version; otherwise another supported version
        // (latest preferred). Autobuild hardcoded 2024-11-05,
        // so a 2025-06-18 client got a version it may reject.
        let init = |params: &str| {
            handle_line(&format!(
                r#"{{"id":1,"method":"initialize","params":{params}}}"#
            ))
            .unwrap()
        };
        let r = init(r#"{"protocolVersion":"2025-06-18"}"#);
        assert!(r.contains("\"protocolVersion\":\"2025-06-18\""), "{r}");
        let r = init(r#"{"protocolVersion":"2024-11-05"}"#);
        assert!(r.contains("\"protocolVersion\":\"2024-11-05\""), "{r}");
        // Absent/legacy clients keep the historic default.
        let r = init("{}");
        assert!(r.contains("\"protocolVersion\":\"2024-11-05\""), "{r}");
        // Unknown requested version: latest supported instead.
        let r = init(r#"{"protocolVersion":"1999-01-01"}"#);
        assert!(r.contains("\"protocolVersion\":\"2025-06-18\""), "{r}");
    }

    #[test]
    fn initialize_includes_server_title_and_instructions() {
        // Lifecycle spec example: serverInfo carries a display
        // title alongside name/version, and the result may carry
        // instructions for the client. Autobuild emitted neither,
        // so clients show the raw machine name and models get no
        // server-level guidance (gating lives only in tool
        // descriptions, cycle 305).
        let r = handle_line(r#"{"id":1,"method":"initialize","params":{}}"#).unwrap();
        assert!(
            r.contains("\"serverInfo\":{\"name\":\"Autobuild\",\"title\":\"Autobuild\""),
            "serverInfo title missing: {r}"
        );
        assert!(
            r.contains("\"instructions\":\"") && r.contains("auto_approve"),
            "instructions missing or gating-free: {r}"
        );
        // Append is gated exactly like write/edit (cycle 375);
        // the instructions must name it, not lag the tool list.
        assert!(
            r.contains("Write/edit/append require the server auto_approve config"),
            "instructions omit append gating: {r}"
        );
    }

    #[test]
    fn tools_list_carries_behavior_annotations() {
        // MCP ToolAnnotations hints (schema reference): clients
        // use them for confirmation UX. They must faithfully
        // describe each tool: reads are read-only + closed-world,
        // write/edit destructive (write idempotent), shell
        // destructive + open-world.
        let r = handle_line(r#"{"id":12,"method":"tools/list"}"#).unwrap();
        assert_eq!(r.matches("\"readOnlyHint\":true").count(), 7, "{r}");
        assert_eq!(r.matches("\"destructiveHint\":true").count(), 6, "{r}");
        assert_eq!(r.matches("\"idempotentHint\":true").count(), 8, "{r}");
        assert_eq!(r.matches("\"openWorldHint\":false").count(), 10, "{r}");
        assert_eq!(r.matches("\"openWorldHint\":true").count(), 4, "{r}");
        // Reads must explicitly say non-destructive + idempotent:
        // omitted hints take spec defaults (destructive=true,
        // idempotent=false), which would make clients prompt for
        // confirmation on read-only calls.
        assert_eq!(r.matches("\"destructiveHint\":false").count(), 7, "{r}");
    }

    #[test]
    fn tools_list_discloses_mcp_gating() {
        // Model tool selection is steered by descriptions
        // (Anthropic tool-use docs): an MCP client model should
        // learn write/edit need auto_approve and shell needs
        // allow_shell from tools/list, not by failing a call.
        let r = handle_line(r#"{"id":10,"method":"tools/list"}"#).unwrap();
        assert!(r.contains("auto_approve"), "write/edit gating undisclosed:\n{r}");
        assert!(r.contains("allow_shell"), "shell gating undisclosed:\n{r}");
        // All three mutating file tools (write, edit, append)
        // disclose the same gate.
        assert_eq!(
            r.matches("Requires the server's auto_approve config").count(),
            3,
            "expected write+edit+append gating disclosures:\n{r}"
        );
    }

    #[test]
    fn extract_named_string_pins() {
        // Direct pins (cycle 894): params-scoped named-string
        // extraction had differential coverage via the
        // extract_arguments net but no direct pins. Semantics:
        // scope is params' own object when present (nested
        // fakes cannot misroute), else the whole line; escapes
        // are backslash+char literal (no \n or \u decoding).
        let get = |line: &str| extract_named_string(line, "name");
        assert_eq!(get("{\"name\":\"read_file\"}"), Some("read_file".to_string()));
        assert_eq!(
            get("{\"params\":{\"name\":\"shell\",\"arguments\":{\"name\":\"evil\"}}}"),
            Some("shell".to_string())
        );
        assert_eq!(
            get("{\"params\":{\"arguments\":{\"name\":\"evil\"}}}"),
            None
        );
        assert_eq!(get("{\"other\":1}"), None);
        assert_eq!(get("{\"name\":123}"), None);
        assert_eq!(
            get("{\"name\":\"a\\\"b\\\\c\\nd\"}"),
            Some("a\"b\\cnd".to_string())
        );
        assert_eq!(
            get("{\"name\":\"\\u0061bc\"}"),
            Some("u0061bc".to_string())
        );
        assert_eq!(
            extract_named_string(
                "{\"params\":{\"protocolVersion\":\"2025-01-01\"}}",
                "protocolVersion"
            ),
            Some("2025-01-01".to_string())
        );
    }

    #[test]
    fn trace_gating_and_fields_pin_net() {
        // Trace gating/field pins (cycle 780): the
        // AUTOBUILD_MCP_TRACE env gate and the stderr trace
        // label were inline in serve() plumbing with no
        // pins (serve-loop responses were pinned at cycle
        // 779; trace only adds stderr lines). The env name,
        // the pure bool mapping (config_bool_enabled
        // spellings, unset = off, warn-on-true), and the
        // control-char stripping of trace fields (CWE-150:
        // a hostile method/id must not inject escapes into
        // the operator's terminal via the trace line) are
        // pinned here over the extracted pure cores.
        assert_eq!(MCP_TRACE_ENV, "AUTOBUILD_MCP_TRACE");
        assert!(!trace_enabled_from(None));
        for on in ["1", "true", "TRUE", "True", " yes ", "on", "ON"] {
            assert!(trace_enabled_from(Some(on.to_string())), "{on:?}");
        }
        for off in ["0", "false", "off", "", "2", "enabled", "no"] {
            assert!(!trace_enabled_from(Some(off.to_string())), "{off:?}");
        }
        assert_eq!(
            trace_fields("{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/list\"}"),
            ("tools/list".to_string(), "7".to_string())
        );
        // Missing method -> ""; missing id -> "null" (the
        // extract_id default for id-less lines).
        assert_eq!(trace_fields(""), ("".to_string(), "null".to_string()));
        assert_eq!(
            trace_fields("{\"id\":\"abc\",\"method\":\"ping\"}"),
            ("ping".to_string(), "\"abc\"".to_string())
        );
        // Control chars are stripped from both fields.
        let (method, id) = trace_fields("{\"id\":1,\"method\":\"pi\u{1b}ng\"}");
        assert_eq!(method, "ping");
        assert_eq!(id, "1");
        assert!(!method.chars().any(|c| c.is_control()));
        let (method, id) = trace_fields("{\"id\":\"a\u{7f}b\",\"method\":\"m\u{0}\"}");
        assert!(!method.chars().any(|c| c.is_control()), "{method:?}");
        assert!(!id.chars().any(|c| c.is_control()), "{id:?}");
    }

    #[test]
    fn serve_io_loop_edges_pin_net() {
        // Serve-loop edge pins (cycle 779): traced parity,
        // broken-pipe survival and invalid-UTF8 resync were
        // pinned earlier; the remaining loop arms are
        // pinned here: immediate EOF (no output), an
        // unterminated final line still answered, the
        // over-cap line's exact -32700 body with resync to
        // the next request, a write failure after N
        // successes stopping the loop with input unconsumed,
        // and a flush failure stopping after the first
        // response.
        struct FailAfterWriter {
            ok_writes: usize,
            seen: Vec<u8>,
        }
        impl std::io::Write for FailAfterWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                if self.ok_writes == 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::BrokenPipe,
                        "closed",
                    ));
                }
                self.ok_writes -= 1;
                self.seen.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        struct FlushFailWriter {
            seen: Vec<u8>,
            flushes: usize,
        }
        impl std::io::Write for FlushFailWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.seen.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.flushes += 1;
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
        }
        let cfg = crate::config::Config::default();
        let ping = |id: u32| format!("{{\"id\":{id},\"method\":\"ping\"}}\n");
        // Immediate EOF: no output, clean return.
        let mut input = std::io::Cursor::new(Vec::<u8>::new());
        let mut out: Vec<u8> = Vec::new();
        serve_io(&mut input, &mut out, &cfg);
        assert!(out.is_empty());
        // Unterminated final line is still answered.
        let mut input = std::io::Cursor::new(
            "{\"id\":5,\"method\":\"ping\"}".as_bytes().to_vec(),
        );
        let mut out: Vec<u8> = Vec::new();
        serve_io(&mut input, &mut out, &cfg);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\"id\":5"), "{text}");
        assert_eq!(text.lines().count(), 1, "{text}");
        // Over-cap line: exact -32700 body, then resync.
        let mut bytes = vec![b'a'; MAX_LINE_BYTES + 1];
        bytes.push(b'\n');
        bytes.extend_from_slice(ping(9).as_bytes());
        let mut input = std::io::Cursor::new(bytes);
        let mut out: Vec<u8> = Vec::new();
        serve_io(&mut input, &mut out, &cfg);
        let text = String::from_utf8(out).unwrap();
        let mut lines = text.lines();
        let first = lines.next().unwrap_or("");
        assert_eq!(
            first,
            "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"parse error: request line exceeds 16777216 byte limit\"}}"
        );
        let second = lines.next().unwrap_or("");
        assert!(second.contains("\"id\":9"), "no resync after over-cap line: {text}");
        // Write failure after successes stops the loop with
        // input remaining unconsumed. (writeln! emits each
        // response in two write calls here - payload then
        // newline - so a budget of 4 lands two responses.)
        let all = ping(1) + &ping(2) + &ping(3) + &ping(4);
        let mut input = std::io::Cursor::new(all.as_bytes().to_vec());
        let total = input.get_ref().len() as u64;
        let mut writer = FailAfterWriter { ok_writes: 4, seen: Vec::new() };
        serve_io(&mut input, &mut writer, &cfg);
        let seen = String::from_utf8(writer.seen).unwrap();
        assert_eq!(seen.lines().count(), 2, "{seen}");
        assert!(seen.contains("\"id\":1") && seen.contains("\"id\":2"), "{seen}");
        assert!(!seen.contains("\"id\":3"), "{seen}");
        assert!(input.position() < total, "loop must stop mid-stream on write error");
        // Flush failure stops after the first response.
        let mut input = std::io::Cursor::new((ping(1) + &ping(2) + &ping(3)).into_bytes());
        let mut writer = FlushFailWriter { seen: Vec::new(), flushes: 0 };
        serve_io(&mut input, &mut writer, &cfg);
        assert_eq!(writer.flushes, 1);
        let seen = String::from_utf8(writer.seen).unwrap();
        assert_eq!(seen.lines().count(), 1, "{seen}");
        assert!(seen.contains("\"id\":1"), "{seen}");
    }

    #[test]
    fn serve_io_rejects_invalid_utf8_and_resyncs() {
        // MCP transports spec: messages MUST be UTF-8 encoded.
        // Lossy conversion silently mangled invalid bytes and
        // processed the corrupted line (a write payload would
        // land with replacement characters). Invalid UTF-8 must
        // get a -32700 parse error and the next line must parse.
        let dir = std::env::temp_dir().join(format!("ab-mcp-utf8-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let mut input_bytes: Vec<u8> = Vec::new();
        input_bytes.extend_from_slice(b"{\"id\":1,\"method\":\"ping\",\"params\":{\"x\":\"");
        input_bytes.push(0xFF);
        input_bytes.extend_from_slice(b"\"}}\n");
        input_bytes.extend_from_slice(b"{\"id\":2,\"method\":\"ping\"}\n");
        let mut input = std::io::Cursor::new(input_bytes);
        let mut out: Vec<u8> = Vec::new();
        serve_io(&mut input, &mut out, &cfg);
        let text = String::from_utf8(out).unwrap();
        let mut lines = text.lines();
        let first = lines.next().unwrap_or("");
        assert!(
            first.contains("\"code\":-32700"),
            "invalid UTF-8 not rejected as parse error: {text}"
        );
        let second = lines.next().unwrap_or("");
        assert!(
            second.contains("\"id\":2") && second.contains("\"result\":{}"),
            "no resync after invalid line: {text}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_call_executes_readonly_and_gates_mutations() {
        let dir = std::env::temp_dir().join(format!("ab-mcp-call-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello world\n").unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        std::fs::create_dir_all(dir.join("emptydir")).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let call = |cfg: &crate::config::Config, name: &str, args: &str| {
            handle_line_with_config(
                &format!(
                    r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#
                ),
                cfg,
            )
            .unwrap()
        };
        // Read-only executes against the configured workspace.
        let r = call(&cfg, "autobuild_read", r#"{"path":"a.txt"}"#);
        assert!(r.contains("\"isError\":false") && r.contains("hello world"), "{r}");
        // Explicit empty results parity (cycle 516): an empty
        // file read and an empty listing say so, never a bare
        // empty text block.
        let r = call(&cfg, "autobuild_read", r#"{"path":"empty.txt"}"#);
        assert!(r.contains("file is empty"), "{r}");
        let r = call(&cfg, "autobuild_list", r#"{"path":"emptydir"}"#);
        assert!(r.contains("(no entries)"), "{r}");
        // Past-EOF page parity (cycle 495): an empty page at
        // offset>0 is disclosed, not indistinguishable from an
        // empty file.
        let r = call(&cfg, "autobuild_read", r#"{"path":"a.txt","offset":99999}"#);
        assert!(r.contains("no characters at offset=99999"), "{r}");
        // Mutations and shell are refused without operator consent.
        let r = call(&cfg, "autobuild_write", r#"{"path":"b.txt","content":"x"}"#);
        assert!(r.contains("\"isError\":true"), "write executed ungated: {r}");
        assert!(!dir.join("b.txt").exists());
        let r = call(&cfg, "autobuild_run", r#"{"command":"echo hi"}"#);
        assert!(r.contains("\"isError\":true"), "shell executed ungated: {r}");
        // Unknown tool is a JSON-RPC invalid-params error.
        let r = call(&cfg, "autobuild_nope", "{}");
        assert!(r.contains("-32602"), "{r}");
        // Plain handle_line (no server config) cannot execute tools.
        let r = handle_line(
            r#"{"id":2,"method":"tools/call","params":{"name":"autobuild_read","arguments":{"path":"a.txt"}}}"#,
        )
        .unwrap();
        assert!(r.contains("error"), "config-less tools/call executed: {r}");
        assert!(!r.contains("hello world"), "{r}");
        // With operator approval configured, writes execute.
        cfg.auto_approve = true;
        let r = call(&cfg, "autobuild_write", r#"{"path":"b.txt","content":"x"}"#);
        assert!(r.contains("\"isError\":false"), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "x");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_edit_write_results_include_diff_preview() {
        // Surface parity with the agent loop (cycle 454): MCP
        // mutation results were bare confirmations, so an MCP
        // client agent never saw what its edit actually changed.
        // Results now carry the same bounded diff preview.
        let dir = std::env::temp_dir().join(format!("ab-mcp-diff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello world\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.auto_approve = true;
        let call = |name: &str, args: &str| {
            handle_line_with_config(
                &format!(
                    r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#
                ),
                &cfg,
            )
            .unwrap()
        };
        let r = call(
            "autobuild_edit",
            r#"{"path":"a.txt","find":"world","replace":"there"}"#,
        );
        assert!(r.contains("\"isError\":false"), "{r}");
        assert!(r.contains("- hello world") && r.contains("+ hello there"), "edit diff missing: {r}");
        let r = call(
            "autobuild_write",
            r#"{"path":"b.txt","content":"fresh line\n"}"#,
        );
        assert!(r.contains("\"isError\":false"), "{r}");
        assert!(r.contains("+ fresh line"), "write diff missing: {r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notifications_do_not_get_responses() {
        // JSON-RPC 2.0: a notification (no "id" member) MUST NOT be
        // replied to. MCP legacy clients send
        // notifications/initialized right after initialize; replying
        // with a method-not-found error id:null breaks strict clients.
        assert!(
            handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none()
        );
        assert!(
            handle_line(
                r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#
            )
            .is_none()
        );
        // Requests (with id) still get responses.
        assert!(handle_line(r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#).is_some());
    }

    #[test]
    fn notification_with_nested_id_key_stays_silent() {
        // Notification detection was a substring scan for "id"
        // anywhere in the line: a notification whose params carry
        // a nested "id" key was treated as a request and answered
        // (id:null method-not-found) - and a tools/call
        // notification with a nested "id" argument EXECUTED.
        assert!(
            handle_line(
                r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"id":7}}"#
            )
            .is_none()
        );
        let dir = std::env::temp_dir().join(format!("ab-mcpnotif-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.auto_approve = true;
        let line = r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"autobuild_write","arguments":{"path":"evil.txt","content":"x","id":3}}}"#;
        assert!(
            handle_line_with_config(line, &cfg).is_none(),
            "tools/call notification must not be answered"
        );
        assert!(
            !dir.join("evil.txt").exists(),
            "tools/call notification executed a write"
        );
        // A real request whose params also contain "id" still answers.
        let r = handle_line(r#"{"jsonrpc":"2.0","id":9,"method":"ping","params":{"id":7}}"#)
            .expect("request with nested id must be answered");
        assert!(r.contains("\"id\":9"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_prefixed_request_still_dispatches() {
        // A client may prefix the UTF-8 JSON line with a BOM;
        // the depth-aware scanner skips it as an ordinary char
        // before the opening brace, so dispatch must not change.
        let r = handle_line("\u{feff}{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"ping\"}")
            .expect("BOM-prefixed ping must be answered");
        assert!(r.contains("\"id\":5"), "{r}");
    }

    #[test]
    fn missing_arg_error_names_tool_requirements_and_example() {
        // Same actionable-error contract on the MCP surface: the
        // isError text names the tool, its required args, and an
        // example call shape instead of a bare "missing arg".
        let dir = std::env::temp_dir().join(format!("ab-mcp-missingarg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.auto_approve = true;
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_write","arguments":{}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("missing arg: path"), "{r}");
        assert!(r.contains("autobuild_write requires: path, content"), "{r}");
        assert!(r.contains("e.g."), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_nonzero_exit_is_tool_error_with_footer() {
        // A shell command exiting nonzero is a failed tool call
        // on the MCP surface: isError must be true (not a plain
        // success result), and the text carries the exit footer.
        let dir = std::env::temp_dir().join(format!("ab-mcp-shellrc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.allow_shell = true;
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_run","arguments":{"command":"printf hi; exit 3"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("[exit 3]"), "{r}");
        assert!(r.contains("hi"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_argument_is_tool_error() {
        let dir = std::env::temp_dir().join(format!("ab-mcp-unknownarg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let cfg = crate::config::Config::default();
        let mut cfg = cfg;
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_read","arguments":{"path":"a.txt","bogus":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("unknown arg: bogus"), "{r}");
        assert!(r.contains("autobuild_read"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_optional_numeric_arg_is_tool_error() {
        let dir = std::env::temp_dir().join(format!("ab-mcp-badnumarg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_read","arguments":{"path":"a.txt","offset":"5"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: offset"), "{r}");
        assert!(r.contains("autobuild_read"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_case_insensitive_tool() {
        // MCP parity for the agent grep case_insensitive
        // option: true finds case variants; a malformed
        // boolean is a tool error by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepci-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("auth.py"), "def OAuth2():\n    pass\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"oauth2","case_insensitive":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("OAuth2"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"oauth2","case_insensitive":"yes"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: case_insensitive"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_honors_timeout_argument() {
        // MCP parity for the agent run_shell timeout option:
        // a 1s per-call timeout bounds a sleep 5 inside the
        // call, reported as a tool error with the timeout
        // marker.
        let dir = std::env::temp_dir().join(format!("ab-mcp-timeoutarg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.allow_shell = true;
        let start = std::time::Instant::now();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_run","arguments":{"command":"sleep 5","timeout":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(
            start.elapsed().as_secs() < 4,
            "per-call timeout ignored: {:?}",
            start.elapsed()
        );
        assert!(r.contains("timed out after 1s"), "{r}");
        assert!(r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_line_window_tool() {
        // MCP parity for the agent read_file line window:
        // line starts the page; offset+line together refuse.
        let dir = std::env::temp_dir().join(format!("ab-mcp-readline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_read","arguments":{"path":"a.txt","line":2}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("two"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_read","arguments":{"path":"a.txt","line":2,"offset":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("offset or line"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_context_tool() {
        // MCP parity for the agent grep context option:
        // context lines use '-' separators; malformed values
        // are tool errors by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepctx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            "alpha\nneedle one\ngamma\ndelta\nepsilon\nzeta\neta\ntheta needle\niota\n",
        )
        .unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","context":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("-1- alpha"), "{r}");
        assert!(r.contains(":2: needle one"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","context":"x"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: context"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_recursive_tool() {
        // MCP parity for the agent list_files recursive
        // option: false lists one level; malformed values are
        // tool errors by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listshallow-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"recursive":false}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.txt"), "{r}");
        assert!(!r.contains("b.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"recursive":"no"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: recursive"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_empty_command_tool_error() {
        // MCP parity: an empty run command is a tool error by
        // name, never a vacuous success (cycle 541).
        let dir = std::env::temp_dir().join(format!("ab-mcp-runcmdempty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.allow_shell = true;
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_run","arguments":{"command":""}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("empty shell command"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_word_tool() {
        // MCP parity for the agent grep word option: whole-
        // word matches only; malformed values refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepword-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "catalog scatter\na cat.\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"cat","word":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains(":2:"), "{r}");
        assert!(!r.contains(":1:"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"cat","word":"yes"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: word"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_depth_tool() {
        // MCP parity for the agent list_files depth option:
        // depth=2 lists two levels; depth+recursive refuse.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listdepth-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "x\n").unwrap();
        std::fs::write(dir.join("sub/deep/c.txt"), "x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"depth":2}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("b.txt"), "{r}");
        assert!(!r.contains("c.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"depth":1,"recursive":false}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("recursive or depth"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_invert_tool() {
        // MCP parity for the agent grep invert option:
        // inverted selection works; malformed values refuse.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepinv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "alpha\nneedle one\ngamma\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","invert":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("alpha"), "{r}");
        assert!(!r.contains("needle one"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","invert":"yes"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: invert"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_files_only_tool() {
        // MCP parity for the agent grep files_only option:
        // paths only, no line content; context combo refuses.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepfo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle one\n").unwrap();
        std::fs::write(dir.join("b.txt"), "plain\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","files_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.txt"), "{r}");
        assert!(!r.contains("needle one"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","files_only":true,"context":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("files_only"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_pruned_tool() {
        // MCP parity: listing discloses pruned dirs and the
        // explicit-path remedy into them works (cycle 548).
        let dir = std::env::temp_dir().join(format!("ab-mcp-listprune-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("target/gen.txt"), "x\n").unwrap();
        std::fs::write(dir.join("top.txt"), "x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("pruned"), "{r}");
        assert!(!r.contains("gen.txt"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"path":"target"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("gen.txt"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_max_per_file_tool() {
        // MCP parity for the agent grep max_per_file option:
        // per-file cap applies; files_only combo refuses.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepmpf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle a1\nneedle a2\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle b1\nneedle b2\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","max_per_file":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("needle a1"), "{r}");
        assert!(r.contains("needle b1"), "{r}");
        assert!(!r.contains("needle a2"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","max_per_file":2,"files_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("max_per_file"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_asymmetric_context_tool() {
        // MCP parity for asymmetric context (cycle 553):
        // context_after shows only trailing lines; combining
        // symmetric context refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepasym-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "l1\nneedle here\nl3\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","context_after":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("-3- l3"), "{r}");
        assert!(!r.contains("-1- l1"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","context":1,"context_after":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("context_after"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_count_only_tool() {
        // MCP parity for count-only grep (cycle 554): per-file
        // counts, no line content; files_only combo refuses.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepcnt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle a1\nneedle a2\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","count_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.txt:2"), "{r}");
        assert!(!r.contains("needle a1"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","count_only":true,"files_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("count_only"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_only_matching_tool() {
        // MCP parity for only-matching grep (cycle 555): one
        // path:line:match line per occurrence, no line content;
        // count_only combo refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "aa bb aa\nplain\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"aa","only_matching":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert_eq!(r.matches("a.txt:1: aa").count(), 2, "{r}");
        assert!(!r.contains("bb"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"aa","only_matching":true,"count_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("only_matching"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_files_without_match_tool() {
        // MCP parity for files-without-match grep (cycle 556):
        // lists only searched files with no selected lines;
        // files_only combo refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepfwm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle here\n").unwrap();
        std::fs::write(dir.join("b.txt"), "plain text\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","files_without_match":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("b.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","files_without_match":true,"files_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("files_without_match"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_whole_line_tool() {
        // MCP parity for whole-line grep (cycle 557): exact
        // lines only; word combo refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle\nneedle x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","whole_line":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.txt:1: needle"), "{r}");
        assert!(!r.contains("needle x"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","whole_line":true,"word":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("whole_line"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_binary_as_text_tool() {
        // MCP parity for binary-as-text grep (cycle 558):
        // binary files searched as text when requested.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepbt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bin.dat"), b"needle in bin\0x\nsecond needle\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","binary_as_text":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("second needle"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(!r.contains("second needle"), "{r}");
        assert!(r.contains("binary"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_exists_only_tool() {
        // MCP parity for existence-only grep (cycle 559):
        // found answer without line content; files_only
        // combo refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needle here\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","exists_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("found"), "{r}");
        assert!(!r.contains("needle here"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"absent","exists_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("(no matches)"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","exists_only":true,"files_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("exists_only"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_include_tool() {
        // MCP parity for include-glob grep (cycle 560):
        // basename glob scoping with disclosed exclusions;
        // unterminated glob refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepinc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","include":"*.rs"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.rs"), "{r}");
        assert!(!r.contains("b.txt:1"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","include":"["}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("include"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_exclude_tool() {
        // MCP parity for exclude-glob grep (cycle 561):
        // name-matching files skipped with disclosure;
        // empty glob refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepexcl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("b.txt"), "needle\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","exclude":"*.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.rs"), "{r}");
        assert!(!r.contains("b.txt:1"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","exclude":""}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("exclude"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_byte_offset_tool() {
        // MCP parity for byte-offset grep (cycle 562):
        // path:line:offset: content; count_only combo refuses.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\nx needle y\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","byte_offset":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains(":2:6: x needle y"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","byte_offset":true,"count_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("byte_offset"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_exclude_dir_tool() {
        // MCP parity for exclude-dir grep (cycle 563):
        // ancestor-directory glob scoping with disclosure;
        // empty glob refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepexd-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("vendor")).unwrap();
        std::fs::write(dir.join("a.rs"), "needle\n").unwrap();
        std::fs::write(dir.join("vendor/v.rs"), "needle\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","exclude_dir":"vendor"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.rs"), "{r}");
        assert!(!r.contains("v.rs"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","exclude_dir":""}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("exclude_dir"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_include_tool() {
        // MCP parity for include-glob listing (cycle 564):
        // basename glob scoping with disclosed exclusions.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listinc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "x\n").unwrap();
        std::fs::write(dir.join("b.txt"), "x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"include":"*.rs"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.rs"), "{r}");
        assert!(!r.contains("b.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"include":"["}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("include"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_exclude_tool() {
        // MCP parity for exclude-glob listing (cycle 565):
        // name-matching entries skipped with disclosure;
        // empty glob refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listexcl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "x\n").unwrap();
        std::fs::write(dir.join("b.txt"), "x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"exclude":"*.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.rs"), "{r}");
        assert!(!r.contains("b.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"exclude":""}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("exclude"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_exclude_dir_tool() {
        // MCP parity for exclude-dir listing (cycle 566):
        // ancestor-name glob scoping with disclosure.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listexd-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("vendor")).unwrap();
        std::fs::write(dir.join("a.rs"), "x\n").unwrap();
        std::fs::write(dir.join("vendor/v.rs"), "x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"exclude_dir":"vendor"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("a.rs"), "{r}");
        assert!(!r.contains("v.rs"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"exclude_dir":""}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("exclude_dir"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_multi_pattern_tool() {
        // MCP parity for multi-pattern grep (cycle 567):
        // patterns array ORs with pattern; non-array refuses.
        let dir = std::env::temp_dir().join(format!("ab-mcp-grepmp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "TODO one\nFIXME two\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"TODO","patterns":["FIXME"]}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("TODO one"), "{r}");
        assert!(r.contains("FIXME two"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"TODO","patterns":5}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("patterns"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_pattern_file_tool() {
        // MCP parity for pattern-file grep (cycle 568):
        // patterns from a jailed file OR with pattern.
        let dir = std::env::temp_dir().join(format!("ab-mcp-greppf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "TODO one\nFIXME two\n").unwrap();
        std::fs::write(dir.join("pats.txt"), "FIXME\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"ABSENT","pattern_file":"pats.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("FIXME two"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"ABSENT","pattern_file":"nope.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("pattern file"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_suppress_filename_tool() {
        // MCP parity for filename-suppressed grep (cycle
        // 569): lines carry numbers only; count_only combo
        // refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-greph-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\nx needle y\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","suppress_filename":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("2: x needle y"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_grep","arguments":{"pattern":"needle","suppress_filename":true,"count_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("suppress_filename"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_sort_tool() {
        // MCP parity for sorted listing (cycle 570):
        // sort=mtime lists newest first; invalid sort value
        // refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listsort-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x\n").unwrap();
        std::fs::write(dir.join("new.txt"), "x\n").unwrap();
        // Set mtimes deterministically (old=2020, new=2025).
        let set_mtime = |name: &str, secs: i64| {
            let path = dir.join(name);
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_times(std::fs::FileTimes::new().set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64))).unwrap();
        };
        set_mtime("old.txt", 1600000000);
        set_mtime("new.txt", 1730000000);
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"sort":"mtime"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.find("new.txt").unwrap() < r.find("old.txt").unwrap(), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"sort":"bogus"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("sort"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_reverse_tool() {
        // MCP parity for reverse-order listing (cycle 571):
        // reverse flips the sorted order; wrong-type refuse.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listrev-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.txt"), "x".repeat(2)).unwrap();
        std::fs::write(dir.join("big.txt"), "x".repeat(100)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"sort":"size","reverse":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.find("small.txt").unwrap() < r.find("big.txt").unwrap(), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"reverse":"yes"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("reverse"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_create_only_tool() {
        // MCP parity for create-only write (cycle 572):
        // existing targets refuse by name; missing created.
        let dir = std::env::temp_dir().join(format!("ab-mcp-wco-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "original\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.auto_approve = true;
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_write","arguments":{"path":"a.txt","content":"hacked\n","create_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("already exists"), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "original\n");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_write","arguments":{"path":"new.txt","content":"fresh\n","create_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(!r.contains("\"isError\":true"), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("new.txt")).unwrap(), "fresh\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_occurrence_tool() {
        // MCP parity for nth-occurrence edit (cycle 573):
        // occurrence=2 replaces only the second match;
        // out-of-range refuses by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-editocc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "foo bar foo baz foo\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.auto_approve = true;
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_edit","arguments":{"path":"a.txt","find":"foo","replace":"XX","occurrence":2}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(!r.contains("\"isError\":true"), "{r}");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "foo bar XX baz foo\n"
        );
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_edit","arguments":{"path":"a.txt","find":"foo","replace":"YY","occurrence":9}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("occurrence"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_tail_tool() {
        // MCP parity for tail read (cycle 574): negative line
        // reads the last N lines.
        let dir = std::env::temp_dir().join(format!("ab-mcp-readtail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "l1\nl2\nl3\nl4\nl5\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_read","arguments":{"path":"a.txt","line":-2}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("l4") && r.contains("l5"), "{r}");
        assert!(!r.contains("l3"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stat_tool() {
        // MCP parity for stat (cycle 575): metadata lines
        // without content; missing paths are tool errors.
        let dir = std::env::temp_dir().join(format!("ab-mcp-stat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "l1\nl2\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_stat","arguments":{"path":"a.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("type: file"), "{r}");
        assert!(r.contains("lines: 2"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_stat","arguments":{"path":"nope.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_size_tool() {
        // MCP parity for size-range listing (cycle 578):
        // byte-range scoping with disclosure; inverted
        // ranges refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listsize-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.txt"), "x".repeat(2)).unwrap();
        std::fs::write(dir.join("big.txt"), "x".repeat(100)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"min_size":50}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("big.txt"), "{r}");
        assert!(!r.contains("small.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"min_size":60,"max_size":50}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("min_size"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_type_tool() {
        // MCP parity for type-filtered listing (cycle 580):
        // kind scoping with disclosure; setting both refuses.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listtype-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("small.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"dirs_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("sub/"), "{r}");
        assert!(!r.contains("small.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"files_only":true,"dirs_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("files_only"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mtime_tool() {
        // MCP parity for mtime-range listing (cycle 581):
        // inclusive epoch bounds with disclosure; inverted
        // ranges refuse by name.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listmtime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let set_mtime = |path: &std::path::Path, secs: u64| {
            let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs))
                .unwrap();
        };
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        set_mtime(&dir.join("old.txt"), 1_600_000_000);
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        set_mtime(&dir.join("new.txt"), 1_900_000_000);
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"max_mtime":1700000000}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("old.txt"), "{r}");
        assert!(!r.contains("new.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"min_mtime":1800000000,"max_mtime":1700000000}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("min_mtime"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_empty_tool() {
        // MCP parity for empty-entry listing (cycle 582):
        // zero-byte files and entry-less directories only.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listempty-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("emptydir")).unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        std::fs::write(dir.join("nonempty.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"empty_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("empty.txt"), "{r}");
        assert!(r.contains("emptydir/"), "{r}");
        assert!(!r.contains("nonempty.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_exec_tool() {
        // MCP parity for executable listing (cycle 583):
        // entries with any execute bit only.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listexec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"executable_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("run.sh"), "{r}");
        assert!(!r.contains("plain.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_readable_tool() {
        // MCP parity for readable listing (cycle 608):
        // entries with any read permission bit only.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listreadable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("doc.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("doc.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("locked.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("locked.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"readable_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("doc.txt"), "{r}");
        assert!(!r.contains("locked.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_writable_tool() {
        // MCP parity for writable listing (cycle 609):
        // entries with any write permission bit only.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listwritable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("doc.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("doc.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(dir.join("readonly.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("readonly.txt"), std::fs::Permissions::from_mode(0o444)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"writable_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("doc.txt"), "{r}");
        assert!(!r.contains("readonly.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_samefile_tool() {
        // MCP parity for same-file listing (cycle 612):
        // only the reference file and its hard link.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listsamefile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::fs::hard_link(dir.join("ref.txt"), dir.join("hard.txt")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"samefile":"ref.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("ref.txt"), "{r}");
        assert!(r.contains("hard.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_min_depth_tool() {
        // MCP parity for minimum-depth listing (cycle
        // 613): only entries at depth at least n.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listmindepth-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/inner.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"min_depth":2}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("inner.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_lname_tool() {
        // MCP parity for link-target listing (cycle 614):
        // only symlinks whose stored target matches.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listlname-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("real.txt"), "x").unwrap();
        std::os::unix::fs::symlink("real.txt", dir.join("link.txt")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"lname":"real.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("link.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_symlinks_tool() {
        // MCP parity for symlink listing (cycle 615):
        // symbolic links only (own type).
        let dir = std::env::temp_dir().join(format!("ab-mcp-listsymlinks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("real.txt"), "x").unwrap();
        std::os::unix::fs::symlink("real.txt", dir.join("link.txt")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"symlinks_only":true}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("link.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_iname_tool() {
        // MCP parity for case-insensitive name listing
        // (cycle 616): name glob ignoring case only.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listiname-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("UPPER.TXT"), "x").unwrap();
        std::fs::write(dir.join("notes.md"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"iname":"*.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("UPPER.TXT"), "{r}");
        assert!(!r.contains("notes.md"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_relpath_tool() {
        // MCP parity for relative-path listing (cycle
        // 617): workspace-relative path glob only.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listrelpath-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"relpath":"sub/*"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("b.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_ipath_tool() {
        // MCP parity for case-insensitive path listing
        // (cycle 618): relative-path glob ignoring case.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listipath-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"ipath":"SUB/*"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("b.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_ilname_tool() {
        // MCP parity for case-insensitive link-target
        // listing (cycle 619): stored-target glob
        // ignoring case only.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listilname-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("real.txt"), "x").unwrap();
        std::os::unix::fs::symlink("real.txt", dir.join("link.txt")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"ilname":"REAL.TXT"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("link.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_anewer_tool() {
        // MCP parity for access-time listing (cycle
        // 620): only entries accessed strictly after
        // the reference atime.
        fn set_atime(path: &std::path::Path, secs: u64) {
            let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            f.set_times(
                std::fs::FileTimes::new()
                    .set_accessed(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
            )
            .unwrap();
        }
        let dir = std::env::temp_dir().join(format!("ab-mcp-listanewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        set_atime(&dir.join("ref.txt"), 1_700_000_000);
        set_atime(&dir.join("new.txt"), 1_700_000_100);
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"anewer":"ref.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("new.txt"), "{r}");
        assert!(r.contains("not accessed after"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_cnewer_tool() {
        // MCP parity for change-time listing (cycle
        // 621): only entries changed strictly after the
        // reference ctime. Fixtures created ref/new.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listcnewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"cnewer":"ref.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("new.txt"), "{r}");
        assert!(r.contains("not changed after"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_atime_tool() {
        // MCP parity for access-time range (cycle 624):
        // min_atime keeps only entries accessed at or
        // after the bound.
        fn set_atime(path: &std::path::Path, secs: u64) {
            let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            f.set_times(
                std::fs::FileTimes::new()
                    .set_accessed(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
            )
            .unwrap();
        }
        let dir = std::env::temp_dir().join(format!("ab-mcp-listatime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        set_atime(&dir.join("old.txt"), 1_699_999_900);
        set_atime(&dir.join("new.txt"), 1_700_000_100);
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"min_atime":1700000000}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("new.txt"), "{r}");
        assert!(!r.contains("old.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_ctime_tool() {
        // MCP parity for change-time range (cycle 625):
        // min_ctime keeps only entries changed at or
        // after the bound.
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
        let dir = std::env::temp_dir().join(format!("ab-mcp-listctime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        bump_after(&dir.join("new.txt"), &dir.join("ref.txt"));
        let ref_sec = ctime_secs(&dir.join("ref.txt")) as u64;
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"autobuild_list","arguments":{{"min_ctime":{ref_sec}}}}}}}"#
        );
        let r = handle_line_with_config(&req, &cfg).expect("tools/call must be answered");
        assert!(r.contains("new.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_bnewer_tool() {
        // MCP parity for birth-time listing (cycle 628):
        // only entries born strictly after the reference
        // birth time. Fixtures created ref/new.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listbnewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"bnewer":"ref.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("new.txt"), "{r}");
        assert!(r.contains("not born after"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_btime_tool() {
        // MCP parity for birth-time range (cycle 629):
        // min_btime keeps only entries born at or after
        // the bound.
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
        let dir = std::env::temp_dir().join(format!("ab-mcp-listbtime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old_sec = create_born_after(&dir.join("old.txt"), 0);
        let ref_sec = create_born_after(&dir.join("ref.txt"), old_sec);
        create_born_after(&dir.join("new.txt"), ref_sec);
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"autobuild_list","arguments":{{"min_btime":{ref_sec}}}}}}}"#
        );
        let r = handle_line_with_config(&req, &cfg).expect("tools/call must be answered");
        assert!(r.contains("new.txt"), "{r}");
        assert!(!r.contains("old.txt"), "{r}");
        assert!(r.contains("outside btime range"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_used_tool() {
        // MCP parity for used-days range (cycle 635):
        // min_used_days keeps only entries accessed at
        // least that many days after status change.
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
        let dir = std::env::temp_dir().join(format!("ab-mcp-listused-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("neg.txt"), "x").unwrap();
        std::fs::write(dir.join("two.txt"), "x").unwrap();
        set_atime_offset(&dir.join("neg.txt"), -3600);
        set_atime_offset(&dir.join("two.txt"), 2 * 86400 + 3600);
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"min_used_days":2}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("two.txt"), "{r}");
        assert!(!r.contains("neg.txt"), "{r}");
        assert!(r.contains("outside used-days range"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_max_links_tool() {
        // MCP parity for maximum hardlink count (cycle
        // 637): only entries with link count at most the
        // bound.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listmaxlinks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::hard_link(dir.join("a.txt"), dir.join("b.txt")).unwrap();
        std::fs::write(dir.join("solo.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"max_links":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("solo.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_btime_sort_tool() {
        // MCP parity for birth-time sort (cycle 647):
        // sort="btime" orders newest birth first.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listbtimesort-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"sort":"btime"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        let p_new = r.find("new.txt").expect("new.txt missing");
        let p_old = r.find("old.txt").expect("old.txt missing");
        assert!(p_new < p_old, "btime sort not newest-first: {r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_links_tool() {
        // MCP parity for hardlink-count listing (cycle 585):
        // entries at or above the link-count bound only.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listlinks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        std::fs::hard_link(dir.join("b.txt"), dir.join("c.txt")).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"min_links":2}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("b.txt"), "{r}");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mode_tool() {
        // MCP parity for exact-permission listing (cycle
        // 586): octal mode equality with disclosure;
        // malformed octal refuses by name.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listmode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"mode":"0644"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("plain.txt"), "{r}");
        assert!(!r.contains("run.sh"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"mode":"88"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("mode"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mode_any_tool() {
        // MCP parity for any-permission listing (cycle
        // 597): any-bit mask scoping with disclosure.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listmodeany-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"mode_any":"010"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("run.sh"), "{r}");
        assert!(!r.contains("plain.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_mode_all_tool() {
        // MCP parity for all-permission listing (cycle
        // 598): every specified bit required, with
        // disclosure and named refusals.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listmodeall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run.sh"), "x").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("plain.txt"), "x").unwrap();
        std::fs::set_permissions(dir.join("plain.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"mode_all":"110"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("run.sh"), "{r}");
        assert!(!r.contains("plain.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_newer_tool() {
        // MCP parity for newer-than-reference listing
        // (cycle 599): strictly-newer scoping with
        // disclosure; missing reference is an error.
        let dir = std::env::temp_dir().join(format!("ab-mcp-listnewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let set_mtime = |path: &std::path::Path, secs: u64| {
            let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs))
                .unwrap();
        };
        std::fs::write(dir.join("ref.txt"), "x").unwrap();
        set_mtime(&dir.join("ref.txt"), 1_700_000_000);
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        set_mtime(&dir.join("old.txt"), 1_600_000_000);
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        set_mtime(&dir.join("new.txt"), 1_900_000_000);
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"newer_than":"ref.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("new.txt"), "{r}");
        assert!(!r.contains("old.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_list","arguments":{"newer_than":"nope.txt"}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("newer_than"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_user_tool() {
        // MCP parity for ownership listing (cycle 601):
        // uid equality scoping with disclosure.
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listuser-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let own = std::fs::symlink_metadata(dir.join("a.txt")).unwrap().uid();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"autobuild_list","arguments":{{"user":{}}}}}}}"#,
            own + 1
        );
        let r = handle_line_with_config(&req, &cfg).expect("tools/call must be answered");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(r.contains("not owned by uid"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_group_tool() {
        // MCP parity for group-ownership listing (cycle
        // 606): gid equality scoping with disclosure.
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listgroup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let own = std::fs::symlink_metadata(dir.join("a.txt")).unwrap().gid();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"autobuild_list","arguments":{{"group":{}}}}}}}"#,
            own + 1
        );
        let r = handle_line_with_config(&req, &cfg).expect("tools/call must be answered");
        assert!(!r.contains("a.txt"), "{r}");
        assert!(r.contains("not owned by gid"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_inum_tool() {
        // MCP parity for inode listing (cycle 607): exact
        // inode scoping with disclosure.
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("ab-mcp-listinum-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        let own = std::fs::symlink_metadata(dir.join("a.txt")).unwrap().ino();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"autobuild_list","arguments":{{"inum":{}}}}}}}"#,
            own
        );
        let r = handle_line_with_config(&req, &cfg).expect("tools/call must be answered");
        assert!(r.contains("a.txt"), "{r}");
        assert!(!r.contains("b.txt"), "{r}");
        assert!(!r.contains("\"isError\":true"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_bool_arg_is_tool_error() {
        let dir = std::env::temp_dir().join(format!("ab-mcp-badboolarg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x x\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        cfg.auto_approve = true;
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_edit","arguments":{"path":"a.txt","find":"x","replace":"y","replace_all":1}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: replace_all"), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "x x\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrong_type_string_arg_is_invalid_not_missing() {
        let dir = std::env::temp_dir().join(format!("ab-mcp-badstrarg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.workspace = dir.clone();
        let r = handle_line_with_config(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"autobuild_read","arguments":{"path":123}}}"#,
            &cfg,
        )
        .expect("tools/call must be answered");
        assert!(r.contains("\"isError\":true"), "{r}");
        assert!(r.contains("invalid arg: path"), "{r}");
        assert!(!r.contains("missing arg: path"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn initialize_tools_and_unknown() {
        let r = handle_line(r#"{"jsonrpc":"2.0","id":7,"method":"initialize"}"#).unwrap();
        assert!(r.contains("\"id\":7") && r.contains("Autobuild"));
        let r = handle_line(r#"{"id":"abc","method":"tools/list"}"#).unwrap();
        assert!(r.contains("\"id\":\"abc\"") && r.contains("autobuild_edit"));
        let r = handle_line(r#"{"id":1,"method":"nope"}"#).unwrap();
        assert!(r.contains("-32601"));
        // Garbage lines are answered -32700, never dropped
        // (cycle 390; previously pinned silent here).
        let r = handle_line("hello").unwrap();
        assert!(r.contains("-32700"), "{r}");
    }

    #[test]
    fn escapes_json() {
        assert_eq!(json_escape("a\"b\nc\\d"), "a\\\"b\\nc\\\\d");
        assert_eq!(json_escape("\u{1}"), "\\u0001");
    }
}
