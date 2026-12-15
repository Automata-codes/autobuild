//! Integration tests for the from-scratch Autobuild codebase (v0.2).
//! Written RED-first: each test names production behaviour that must exist.

use autobuild_lib::cli::{parse_args, Action};
use autobuild_lib::config::Config;
use autobuild_lib::diff::{line_diff, DiffLine};
use autobuild_lib::mcp::{handle_line, json_escape};
use autobuild_lib::provider::{provider_from_config, MockProvider, Provider};
use autobuild_lib::sandbox::{looks_binary, resolve_inside};
use autobuild_lib::session_store::SessionStore;
use autobuild_lib::tools::{edit_replace, grep};
use autobuild_lib::tui::{frame, status_bar};
use std::path::Path;

fn tmpdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("autobuild-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn sandbox_rejects_traversal_and_detects_binary() {
    let ws = tmpdir("sandbox");
    assert!(resolve_inside(&ws, "../escape").is_err());
    assert!(resolve_inside(&ws, "a/b.txt").is_ok());
    assert!(looks_binary(b"hello\0world"));
    assert!(!looks_binary(b"plain text\n"));
}

#[test]
fn diff_marks_removed_and_added_lines() {
    let d = line_diff("keep\nold\n", "keep\nnew\n");
    assert!(d.contains(&DiffLine::Context("keep".into())));
    assert!(d.contains(&DiffLine::Remove("old".into())));
    assert!(d.contains(&DiffLine::Add("new".into())));
}

#[test]
fn edit_replace_and_grep_round_trip() {
    let ws = tmpdir("editgrep");
    std::fs::write(ws.join("note.txt"), "hello autobuild\nsecond line\n").unwrap();
    edit_replace(&ws, "note.txt", "hello", "hi", true, false, None).unwrap();
    let hits = grep(&ws, "autobuild", 10).unwrap();
    assert!(hits.iter().any(|h| h.contains("note.txt:1")), "hits: {hits:?}");
    assert!(edit_replace(&ws, "note.txt", "missing", "x", true, false, None).is_err());
    assert!(edit_replace(&ws, "note.txt", "hi", "x", false, false, None).is_err(), "needs approval");
    let _ = std::fs::remove_dir_all(&ws);
}

#[test]
fn mock_provider_and_factory_behave() {
    let p = MockProvider { model: "m-test".into() };
    let out = p.complete("design a queue", &[]).unwrap();
    assert!(out.contains("design a queue"));
    let mut cfg = Config::default();
    cfg.provider = "mock".to_string();
    let prov = provider_from_config(&cfg);
    assert_eq!(prov.name(), "mock");
    // Default http without a key fails closed (no silent mock).
    if Config::default().api_key().is_none() {
        assert_eq!(provider_from_config(&Config::default()).name(), "error");
    }
}

#[test]
fn cli_parsing_covers_subcommands_and_flags() {
    let a = parse_args(&["--yes".into(), "list".into(), "files".into()]).unwrap();
    assert_eq!(a.action, Action::Once("list files".into()));
    assert!(a.approved);
    let b = parse_args(&["mcp-serve".into()]).unwrap();
    assert_eq!(b.action, Action::McpServe);
    assert!(parse_args(&["--bogus".into()]).is_err());
    let c = parse_args(&["--model=x1".into()]).unwrap();
    assert_eq!(c.model.as_deref(), Some("x1"));
}

#[test]
fn mcp_initialize_and_tools_list() {
    let r = handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#).unwrap();
    assert!(r.contains("\"id\":1") && r.contains("Autobuild"), "r={r}");
    let r = handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
    assert!(r.contains("autobuild_read") && r.contains("autobuild_grep"), "r={r}");
    // Garbage lines are answered -32700, never silently
    // dropped (a waiting client would hang; cycle 390).
    let r = handle_line("not json").unwrap();
    assert!(r.contains("-32700"), "{r}");
    assert_eq!(json_escape("a\"b\nc"), "a\\\"b\\nc");
}

#[test]
fn session_store_round_trips_and_clears() {
    let ws = tmpdir("session");
    let store = SessionStore::new(&ws);
    store.append("user", "hello \"world\"").unwrap();
    store.append("assistant", "line one\nline two").unwrap();
    assert_eq!(store.count(), 2);
    let loaded = store.load();
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].1, "hello \"world\"");
    assert_eq!(loaded[1].1, "line one\nline two");
    store.clear().unwrap();
    assert_eq!(store.count(), 0);
    let _ = std::fs::remove_dir_all(&ws);
}

#[test]
fn tui_frame_is_boxed_and_status_bar_summarises() {
    let f = frame("Autobuild", "hello", "mock · 0 turns", 40);
    assert!(f.starts_with('+') && f.lines().count() >= 4, "frame:\n{f}");
    assert!(status_bar("mock", "autobuild-auto", 3).contains("turns 3"));
    let _ = Path::new("");
}

#[test]
fn test_temp_dir_names_are_unique_guard() {
    // Regression guard (cycle 850, after the collisions
    // fixed at cycles 824/848/849): pid-only temp dir names
    // must be unique across the suites - two tests in one
    // binary share a pid, so a reused name lets parallel
    // tests corrupt each other's workspace. Scans every
    // format!("ab-...") literal in src/ and tests/ sources.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen: std::collections::HashMap<String, String> = Default::default();
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for sub in ["src", "tests"] {
        for entry in std::fs::read_dir(root.join(sub)).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().is_some_and(|e| e == "rs") {
                files.push(p);
            }
        }
    }
    assert!(!files.is_empty());
    let mut seen_tags: std::collections::HashMap<String, String> = Default::default();
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        for line in text.lines() {
            if let Some(start) = line.find("format!(\"ab-") {
                let lit: String = line[start..]
                    .chars()
                    .skip("format!(\"".len())
                    .take_while(|c| *c != '"')
                    .collect();
                if let Some(prev) = seen.insert(lit.clone(), format!("{}", path.display())) {
                    panic!("duplicate temp-dir literal {lit:?} in {prev} and {}", path.display());
                }
            }
            // Tag-helper call sites (tmpdir/tmpws/temp_workspace
            // with a string literal) share the helper's pid
            // suffix, so a repeated tag in one file collides
            // exactly like a repeated literal does.
            for helper in ["tmpdir(\"", "tmpws(\"", "temp_workspace(\""] {
                if let Some(start) = line.find(helper) {
                    let tag: String = line[start + helper.len()..]
                        .chars()
                        .take_while(|c| *c != '"')
                        .collect();
                    let key = format!(
                        "{}:{helper}{tag}",
                        path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
                    );
                    if let Some(prev) = seen_tags.insert(key.clone(), format!("{}", path.display())) {
                        panic!("duplicate temp-dir tag {key:?} in {prev} and {}", path.display());
                    }
                }
            }
        }
    }
}
