//! Autobuild — Automata's professional terminal coding agent.
//! Thin binary shell: parse with `cli`, configure, dispatch.
//! All behaviour lives in the `autobuild_lib` crate (see `src/lib.rs`).

use autobuild_lib::agent::Agent;
use autobuild_lib::cli::{parse_args, Action, ParsedArgs};
use autobuild_lib::config::Config;
use autobuild_lib::{mcp, session, theme};
use std::process::ExitCode;

const HELP: &str = "\
AUTOBUILD  ·  Automata coding agent  (autocodes)

USAGE
  autobuild                      interactive session
  autobuild --tui                framed terminal session
  autobuild \"<prompt>\"           one-shot task, e.g. autobuild \"list files\"
  autobuild doctor               config + workspace health
  autobuild traces               export session transcript as JSONL
  autobuild init                 create ./.autobuild/config + NOTES.md scaffold here
  autobuild mcp-serve            MCP-style server on stdio (tools/list + gated tools/call)
  autobuild --help | --version

FLAGS
  --yes                          approve writes/edits for this run
  --json                         one-shot: emit a single JSON result object on stdout
  --session <name>               named transcript under .autobuild/sessions (<name>.jsonl)
  --allow-shell                  allow shell tool for this run (default off)
  --sandbox-shell                run shell in a bubblewrap sandbox: workspace writable, rest read-only (Linux; env AUTOBUILD_SANDBOX_SHELL)
  --unattended                   pre-approve writes/edits (benchmarks/scripts)
  --model <name>                 override model for this run
  --provider <name>              http (default; offline mock without a key) or mock
  --endpoint <url>               provider endpoint (chat-completions API)
  --max-turns <n>                max model-loop turns per task (default 50, max 200, env AUTOBUILD_MAX_TURNS)
  --verify <cmd>                 gate: run <cmd> after changes; finish only if it passes (env AUTOBUILD_VERIFY)
  --verify-commands <cmds>       gate: run pipe-separated cmds fail-fast in order (env AUTOBUILD_VERIFY_COMMANDS)
  --deny-tools <names>           permission policy: comma-separated tools always denied (env AUTOBUILD_DENY_TOOLS)
  --allow-tools <names>          permission policy: comma-separated gated tools pre-approved (env AUTOBUILD_ALLOW_TOOLS)
  --allow-shell-prefixes <cmds>  permission policy: comma-separated shell prefixes pre-approved (env AUTOBUILD_ALLOW_SHELL_PREFIXES)
  --lessons <path>               episodic memory: injected into context; run outcomes appended (env AUTOBUILD_LESSONS)

EXAMPLES
  autobuild \"read Cargo.toml\"
  autobuild \"grep TODO\"
  autobuild \"edit src/main.rs: old => new\" --yes
  AUTOBUILD_ALLOW_SHELL=1 autobuild \"run cargo test\"
  cargo build --features http  # hosted provider build

Local-first: no telemetry. /clear removes the conversation from memory and disk.
";

/// Checked CLI writes (false on EPIPE/write error): entry-point
/// prints must never panic via println!/eprintln! when stdout or
/// stderr is a closed pipe (cycles 74–76 policy).
fn out_line<W: std::io::Write + ?Sized>(w: &mut W, text: &str) -> bool {
    writeln!(w, "{text}").is_ok()
}

fn out_str<W: std::io::Write + ?Sized>(w: &mut W, text: &str) -> bool {
    w.write_all(text.as_bytes()).is_ok()
}

/// Collect CLI arguments lossily: `env::args()` panics during
/// iteration on any non-UTF-8 argument (std docs, Panics
/// section), so a stray invalid byte in a prompt or path
/// crashed the process (exit 101) before parsing even ran.
/// `args_os` + lossy conversion degrades those bytes to
/// U+FFFD instead - mangled text beats a panic.
fn collect_cli_args<I: Iterator<Item = std::ffi::OsString>>(it: I) -> Vec<String> {
    it.map(|a| a.to_string_lossy().into_owned()).collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = collect_cli_args(std::env::args_os().skip(1));
    let parsed = match parse_args(&args) {
        Ok(p) => p,
        Err(e) => {
            let mut err = std::io::stderr().lock();
            return parse_error_to(&mut err, &e);
        }
    };

    let mut cfg = Config::load();
    apply_parsed_overrides(&mut cfg, &parsed);

    match parsed.action {
        Action::Help => {
            let mut out = std::io::stdout().lock();
            help_to(&mut out)
        }
        Action::Version => {
            let mut out = std::io::stdout().lock();
            version_to(&mut out)
        }
        Action::Doctor => {
            let mut out = std::io::stdout().lock();
            doctor_to(&cfg, &mut out)
        }
        Action::Init => {
            let mut out = std::io::stdout().lock();
            let mut err = std::io::stderr().lock();
            init_action_to(&cfg, &mut out, &mut err)
        }
        Action::McpServe => {
            mcp::serve(&cfg);
            ExitCode::SUCCESS
        }
        Action::Traces => export_traces(&cfg, parsed.session.as_deref()),
        Action::Interactive => {
            if parsed.tui {
                session::interactive_tui_named(&cfg, parsed.session.as_deref());
            } else {
                session::interactive_named(&cfg, parsed.session.as_deref());
            }
            ExitCode::SUCCESS
        }
        Action::Once(prompt) => {
            let mut out = std::io::stdout().lock();
            let mut err = std::io::stderr().lock();
            let store = match session_store_for(&cfg, parsed.session.as_deref()) {
                Ok(s) => s,
                Err(e) => {
                    out_line(&mut err, &format!("autobuild: {e}"));
                    return ExitCode::from(2);
                }
            };
            once_core_store(
                &cfg,
                &prompt,
                parsed.approved,
                parsed.json,
                &store,
                &mut out,
                &mut err,
            )
        }
    }
}

/// One-shot degraded-mode note (cycle 590): Some when the
/// provider stickily dropped its reasoning request after
/// empty replies during the run (cycle 584). Mirrors the
/// one-shot undo note's discoverability role.
fn reasoning_drop_note(agent: &Agent) -> Option<&'static str> {
    agent.provider_reasoning_dropped().then_some(
        "note: reasoning request was dropped after empty replies in this run (sticky for the session; /clear resets it interactively)\n",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasoning_drop_note_only_when_dropped() {
        // One-shot degraded-mode note (cycle 590): silent
        // normally; named only when the provider stickily
        // dropped reasoning after empty replies (cycle 584).
        let cfg = Config::default();
        let mock_agent = Agent::with_provider(
            Box::new(autobuild_lib::provider::MockProvider {
                model: "t".to_string(),
            }),
            &cfg,
        );
        assert!(reasoning_drop_note(&mock_agent).is_none());
        let http_agent = Agent::with_provider(
            Box::new(autobuild_lib::provider::HttpProvider {
                endpoint: "http://127.0.0.1:1/chat".to_string(),
                model: "meta/muse-ember-1.1:free".to_string(),
                api_key: "k".to_string(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(true),
                max_output_tokens: 0,
                temperature: 0.0,
            }),
            &cfg,
        );
        let note = reasoning_drop_note(&http_agent).expect("dropped provider must note");
        assert!(note.contains("reasoning"), "{note}");
        assert!(note.contains("dropped"), "{note}");
    }

    #[test]
    fn init_project_differential_edges() {
        // init_project differential edges net (cycle 703):
        // symlinked .autobuild refused with the exact message
        // and zero writes (scaffold included); create_new
        // semantics - existing config (file, symlink-to-file,
        // dangling symlink, directory) is AlreadyExists and
        // never clobbered; custom config bytes preserved;
        // NOTES.md scaffold is create_new (existing notes and
        // symlinked notes untouched, directory-as-notes
        // tolerated); template content pinned. cfg.workspace
        // is the only input (Config::default + override).
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let base = std::env::temp_dir().join(format!("ab-init703-{}", std::process::id()));
            let cfg_for = |ws: &std::path::Path| {
                let mut c = Config::default();
                c.workspace = ws.to_path_buf();
                c
            };
            let fresh = |label: &str| {
                let ws = base.join(label);
                let _ = std::fs::remove_dir_all(&ws);
                std::fs::create_dir_all(&ws).unwrap();
                ws
            };
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(&base).unwrap();
            // 1) Symlinked .autobuild: exact refusal, no writes.
            let ws = fresh("link-ab");
            let outside = base.join("outside-ab");
            std::fs::create_dir_all(&outside).unwrap();
            symlink(&outside, ws.join(".autobuild")).unwrap();
            let e = init_project(&cfg_for(&ws)).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
            assert_eq!(e.to_string(), "refusing symlinked .autobuild path");
            assert!(!outside.join("config").exists());
            assert!(!ws.join("NOTES.md").exists());
            // 2) Existing custom config preserved byte-for-byte;
            // second init AlreadyExists; scaffold still seeded.
            let ws = fresh("custom");
            std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
            std::fs::write(ws.join(".autobuild").join("config"), "model=custom/model\n").unwrap();
            match init_project(&cfg_for(&ws)).unwrap() {
                InitOutcome::AlreadyExists(p) => assert_eq!(p, ws.join(".autobuild").join("config")),
                InitOutcome::Created(p) => panic!("custom config claimed created: {p:?}"),
            }
            assert_eq!(
                std::fs::read_to_string(ws.join(".autobuild").join("config")).unwrap(),
                "model=custom/model\n"
            );
            let notes = std::fs::read_to_string(ws.join("NOTES.md")).unwrap();
            assert!(notes.starts_with("# NOTES\n"), "{notes:?}");
            assert!(notes.contains("- [ ] (list each required behavior here"), "{notes:?}");
            // 3) Existing NOTES.md never overwritten.
            std::fs::write(ws.join("NOTES.md"), "user notes\n").unwrap();
            let _ = init_project(&cfg_for(&ws)).unwrap();
            assert_eq!(std::fs::read_to_string(ws.join("NOTES.md")).unwrap(), "user notes\n");
            // 4) Symlinked NOTES.md: create_new fails closed;
            // link target untouched, init still succeeds.
            let ws = fresh("link-notes");
            let target = base.join("notes-target.md");
            std::fs::write(&target, "target notes\n").unwrap();
            symlink(&target, ws.join("NOTES.md")).unwrap();
            let _ = init_project(&cfg_for(&ws)).unwrap();
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "target notes\n");
            // 5) Directory in place of NOTES.md: tolerated.
            let ws = fresh("dir-notes");
            std::fs::create_dir_all(ws.join("NOTES.md")).unwrap();
            match init_project(&cfg_for(&ws)).unwrap() {
                InitOutcome::Created(_) => {}
                InitOutcome::AlreadyExists(p) => panic!("fresh init claimed existing: {p:?}"),
            }
            // 6) Config as symlink to an existing file:
            // exists() follows -> AlreadyExists, target intact.
            let ws = fresh("link-config");
            std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
            let ctarget = base.join("config-target");
            std::fs::write(&ctarget, "model=linked\n").unwrap();
            symlink(&ctarget, ws.join(".autobuild").join("config")).unwrap();
            match init_project(&cfg_for(&ws)).unwrap() {
                InitOutcome::AlreadyExists(_) => {}
                InitOutcome::Created(p) => panic!("linked config claimed created: {p:?}"),
            }
            assert_eq!(std::fs::read_to_string(&ctarget).unwrap(), "model=linked\n");
            // 7) Config as DANGLING symlink: exists() false, but
            // create_new refuses -> AlreadyExists, no new file.
            let ws = fresh("dangling-config");
            std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
            symlink(base.join("no-such-target"), ws.join(".autobuild").join("config")).unwrap();
            match init_project(&cfg_for(&ws)).unwrap() {
                InitOutcome::AlreadyExists(_) => {}
                InitOutcome::Created(p) => panic!("dangling config claimed created: {p:?}"),
            }
            assert!(!base.join("no-such-target").exists());
            // 8) Created template content pinned.
            let ws = fresh("template");
            match init_project(&cfg_for(&ws)).unwrap() {
                InitOutcome::Created(p) => {
                    let text = std::fs::read_to_string(p).unwrap();
                    assert!(text.starts_with("# Autobuild project config"), "{text:?}");
                    assert!(text.contains("model=meta/muse-ember-1.1:free\n"), "{text:?}");
                    assert!(text.contains("provider=http\n"), "{text:?}");
                    assert!(text.contains("allow_shell=false\n"), "{text:?}");
                }
                InitOutcome::AlreadyExists(p) => panic!("template claimed existing: {p:?}"),
            }
            // 9) Idempotence: repeated inits keep reporting
            // AlreadyExists and change nothing.
            let before_cfg = std::fs::read(ws.join(".autobuild").join("config")).unwrap();
            let before_notes = std::fs::read(ws.join("NOTES.md")).unwrap();
            for _ in 0..3 {
                match init_project(&cfg_for(&ws)).unwrap() {
                    InitOutcome::AlreadyExists(_) => {}
                    InitOutcome::Created(p) => panic!("re-init claimed created: {p:?}"),
                }
            }
            assert_eq!(std::fs::read(ws.join(".autobuild").join("config")).unwrap(), before_cfg);
            assert_eq!(std::fs::read(ws.join("NOTES.md")).unwrap(), before_notes);
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    #[test]
    fn init_reports_created_vs_existing() {
        // init printed "Created ..." even when the config
        // already existed (or was a directory): the outcome
        // must distinguish created here vs left untouched.
        let dir = std::env::temp_dir().join(format!("ab-initoutcome-{}", std::process::id()));
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        match init_project(&cfg).unwrap() {
            InitOutcome::Created(p) => assert!(p.is_file(), "created path is not a file"),
            InitOutcome::AlreadyExists(p) => panic!("first init claimed existing: {p:?}"),
        }
        let file = dir.join(".autobuild").join("config");
        std::fs::write(&file, "custom\n").unwrap();
        match init_project(&cfg).unwrap() {
            InitOutcome::AlreadyExists(p) => assert_eq!(p, file),
            InitOutcome::Created(p) => panic!("second init claimed created: {p:?}"),
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "custom\n");
        // Config path as a directory: existing, left untouched.
        let dir2 = std::env::temp_dir().join(format!("ab-initoutcome2-{}", std::process::id()));
        std::fs::create_dir_all(dir2.join(".autobuild").join("config")).unwrap();
        let mut cfg2 = Config::default();
        cfg2.workspace = dir2.clone();
        match init_project(&cfg2).unwrap() {
            InitOutcome::AlreadyExists(_) => {}
            InitOutcome::Created(p) => panic!("directory config claimed created: {p:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn init_seeds_notes_scaffold() {
        // Long-horizon harness pattern (Anthropic, effective
        // harnesses for long-running agents): the initializer
        // lays down the progress file up front so every later
        // session starts oriented. Autobuild's loop resumes
        // NOTES.md into context (cycle 301) and doctor shows
        // it (cycle 302) - init should scaffold it, presence-
        // based and never overwriting existing content.
        let dir = std::env::temp_dir().join(format!("ab-initnotes-{}", std::process::id()));
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        match init_project(&cfg).unwrap() {
            InitOutcome::Created(_) => {}
            InitOutcome::AlreadyExists(p) => panic!("first init claimed existing: {p:?}"),
        }
        let notes = dir.join("NOTES.md");
        let skeleton = std::fs::read_to_string(&notes).expect("NOTES.md scaffold missing");
        assert!(skeleton.contains("## Status"), "skeleton lacks Status: {skeleton}");
        assert!(skeleton.contains("## Remaining"), "skeleton lacks Remaining: {skeleton}");
        // Feature checklist (long-running harness pattern):
        // behaviors listed up front, checked only after
        // verification - the anti-premature-victory device.
        assert!(
            skeleton.contains("## Feature checklist"),
            "skeleton lacks Feature checklist: {skeleton}"
        );
        assert!(skeleton.contains("- [ ]"), "skeleton lacks checkbox convention: {skeleton}");
        // Existing notes are never overwritten.
        std::fs::write(&notes, "custom progress\n").unwrap();
        match init_project(&cfg).unwrap() {
            InitOutcome::AlreadyExists(_) => {}
            InitOutcome::Created(p) => panic!("second init claimed created: {p:?}"),
        }
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "custom progress\n");
        // Absent notes are re-seeded even when config exists.
        std::fs::remove_file(&notes).unwrap();
        match init_project(&cfg).unwrap() {
            InitOutcome::AlreadyExists(_) => {}
            InitOutcome::Created(p) => panic!("third init claimed created: {p:?}"),
        }
        assert!(notes.is_file(), "absent NOTES.md not re-seeded");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn traces_export_missing_store_succeeds_empty() {
        // No store yet: empty trace is a success (nothing to
        // export), matching doctor's absent-is-normal stance.
        let dir = std::env::temp_dir().join(format!("ab-tracesempty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        assert_eq!(export_traces(&cfg, None), ExitCode::SUCCESS);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn traces_export_blocked_store_refuses() {
        // Blocked (FIFO) store: refuse by name, export nothing,
        // FAILURE - never a partial or empty-looking success.
        let dir = std::env::temp_dir().join(format!("ab-tracesblock-{}", std::process::id()));
        let sessions = dir.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        let st = std::process::Command::new("mkfifo")
            .arg(sessions.join("session.jsonl"))
            .status()
            .expect("mkfifo available");
        assert!(st.success(), "mkfifo failed");
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        assert_eq!(export_traces(&cfg, None), ExitCode::FAILURE);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn main_once_arm_pin_net() {
        // Once-arm pins (cycle 778): the one-shot dispatch
        // arm (seed from store, run, append-if-seeded,
        // render, undo/reasoning notes, SUCCESS) wrote to
        // locked streams inline and was unpinned end to
        // end. It now delegates to once_to with identical
        // behavior. Pinned with a mock provider: a fresh
        // workspace stays pristine (no store file created,
        // seeded==0 path), a pre-seeded store appends the
        // user prompt and assistant summary after the
        // seeded entry, the rendered turn carries the
        // prompt and perf line, no notes fire on a clean
        // mock turn, and a dead stdout still yields
        // SUCCESS with the appends landed.
        struct FailWriter;
        impl std::io::Write for FailWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        fn mock_cfg(dir: &std::path::Path) -> Config {
            let mut cfg = Config::default();
            cfg.workspace = dir.to_path_buf();
            cfg.provider = "mock".to_string();
            cfg
        }
        let base = std::env::temp_dir().join(format!("ab-oncearm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // Fresh workspace: pristine, no store created.
        let cfg = mock_cfg(&base);
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(
            once_to(&cfg, "say hello once", false, &mut out, &mut err),
            ExitCode::SUCCESS
        );
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("say hello once"), "{text}");
        assert!(text.contains("perf "), "{text}");
        assert!(err.is_empty(), "err: {}", String::from_utf8_lossy(&err));
        let store = autobuild_lib::session_store::SessionStore::new(&base);
        assert!(!store.path.exists(), "fresh one-shot must stay pristine");
        // Seeded workspace: appends land after the seed entry.
        let seeded_dir = base.join("seeded");
        std::fs::create_dir_all(&seeded_dir).unwrap();
        let store2 = autobuild_lib::session_store::SessionStore::new(&seeded_dir);
        store2.append("user", "earlier turn").unwrap();
        store2.append("assistant", "earlier reply").unwrap();
        let cfg2 = mock_cfg(&seeded_dir);
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(
            once_to(&cfg2, "follow up prompt", false, &mut out, &mut err),
            ExitCode::SUCCESS
        );
        let entries = store2.load_recent(10);
        assert_eq!(entries.len(), 4, "{entries:?}");
        assert_eq!(entries[2], ("user".to_string(), "follow up prompt".to_string()));
        assert_eq!(entries[3].0, "assistant");
        // Dead stdout: still SUCCESS, appends still landed.
        let seeded_dir2 = base.join("seeded2");
        std::fs::create_dir_all(&seeded_dir2).unwrap();
        let store3 = autobuild_lib::session_store::SessionStore::new(&seeded_dir2);
        store3.append("user", "earlier turn").unwrap();
        store3.append("assistant", "earlier reply").unwrap();
        let cfg3 = mock_cfg(&seeded_dir2);
        let mut fw = FailWriter;
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(
            once_to(&cfg3, "dead stdout prompt", false, &mut fw, &mut err),
            ExitCode::SUCCESS
        );
        assert_eq!(store3.load_recent(10).len(), 4);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn once_named_session_appends_to_its_own_store() {
        let base = std::env::temp_dir().join(format!("ab-oncenamed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = base.clone();
        cfg.provider = "mock".to_string();
        let work = autobuild_lib::session_store::SessionStore::named(&base, "work").unwrap();
        work.append("user", "earlier work prompt").unwrap();
        work.append("assistant", "earlier work reply").unwrap();
        let default = autobuild_lib::session_store::SessionStore::new(&base);
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = once_core_store(&cfg, "follow up named", false, false, &work, &mut out, &mut err);
        assert_eq!(code, ExitCode::SUCCESS, "err: {}", String::from_utf8_lossy(&err));
        assert_eq!(work.load().len(), 4, "named turn must append to named store");
        assert!(!default.path.exists(), "default store must stay untouched");
        let entries = work.load();
        assert_eq!(entries[2], ("user".to_string(), "follow up named".to_string()));
        assert_eq!(entries[3].0, "assistant");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn once_json_mode_and_honest_exit_codes() {
        // Headless contract: --json emits exactly one JSON object
        // on stdout and exits non-zero on failed turns; the text
        // path shares the same exit classification.
        let base = std::env::temp_dir().join(format!("ab-oncejson-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = base.clone();
        cfg.provider = "mock".to_string();

        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = once_core(&cfg, "say hello json", false, true, &mut out, &mut err);
        assert_eq!(code, ExitCode::SUCCESS, "err: {}", String::from_utf8_lossy(&err));
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.lines().count(), 1, "JSON must be one line: {text:?}");
        assert!(text.trim_start().starts_with('{') && text.trim_end().ends_with('}'), "{text}");
        assert!(text.contains("\"status\":\"ok\""), "{text}");
        assert!(text.contains("\"exit_code\":0"), "{text}");
        assert!(text.contains("\"prompt\":\"say hello json\""), "{text}");
        assert!(text.contains("\"summary\":"), "{text}");
        assert!(!text.contains('›'), "text renderer leaked into JSON: {text}");
        assert!(err.is_empty(), "err: {}", String::from_utf8_lossy(&err));

        // Failed direct command: JSON status error + exit 1, no
        // prompt glyph, stderr still quiet.
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = once_core(&cfg, "read missing-once-json.txt", false, true, &mut out, &mut err);
        assert_eq!(code, ExitCode::from(1));
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.lines().count(), 1, "JSON must be one line: {text:?}");
        assert!(text.contains("\"status\":\"error\""), "{text}");
        assert!(text.contains("\"exit_code\":1"), "{text}");
        assert!(text.contains("Read failed:"), "{text}");
        assert!(err.is_empty(), "err: {}", String::from_utf8_lossy(&err));

        // Text one-shot shares the honest exit code.
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = once_to(&cfg, "read missing-once-text.txt", false, &mut out, &mut err);
        assert_eq!(code, ExitCode::from(1));
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Read failed:"), "{text}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn main_overrides_and_parse_error_pin_net() {
        // Override/parse-error/help pins (cycle 777): the
        // parsed-flags-to-config override block in main()
        // was unpinned wiring (parse_args itself was fuzzed
        // at cycle 654, but applying the result to Config
        // was not), as were the parse-error arm (exit 2 +
        // HELP to stderr) and the help arm. Pinned: defaults
        // leave cfg untouched (incl. never clearing a
        // config-file allow_shell), each override lands via
        // set() semantics (trim, blank-identity keep,
        // max_turns clamps), verify/lessons trust follows
        // presence of the flag (even blank), parse errors
        // render the exact envelope with exit 2, and help
        // writes HELP verbatim with SUCCESS even on a
        // failing writer.
        struct FailWriter;
        impl std::io::Write for FailWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        // Defaults are a no-op (and never clear allow_shell).
        let mut cfg = Config::default();
        cfg.allow_shell = true;
        let (m, p, e, t) = (cfg.model.clone(), cfg.provider.clone(), cfg.endpoint.clone(), cfg.max_turns);
        apply_parsed_overrides(&mut cfg, &ParsedArgs::default());
        assert!(cfg.allow_shell);
        assert_eq!((cfg.model.as_str(), cfg.provider.as_str(), cfg.endpoint.as_str(), cfg.max_turns),
                   (m.as_str(), p.as_str(), e.as_str(), t));
        assert!(!cfg.auto_approve && !cfg.verify_trusted && !cfg.lessons_trusted);
        // Individual overrides.
        let mut cfg = Config::default();
        let mut parsed = ParsedArgs::default();
        parsed.allow_shell = true;
        parsed.unattended = true;
        parsed.model = Some("  spaced/model ".to_string());
        parsed.provider = Some("MOCK".to_string());
        parsed.endpoint = Some("https://example.test/v1".to_string());
        parsed.max_turns = Some(7);
        parsed.verify_command = Some("make check".to_string());
        parsed.lessons_file = Some("notes.md".to_string());
        apply_parsed_overrides(&mut cfg, &parsed);
        assert!(cfg.allow_shell && cfg.auto_approve);
        assert_eq!(cfg.model, "spaced/model");
        assert_eq!(cfg.provider, "MOCK");
        assert_eq!(cfg.endpoint, "https://example.test/v1");
        assert_eq!(cfg.max_turns, 7);
        assert_eq!(cfg.verify_command, "make check");
        assert!(cfg.verify_trusted);
        assert_eq!(cfg.lessons_file, "notes.md");
        assert!(cfg.lessons_trusted);
        // Blank identity keeps current; blank verify still
        // flips trust (presence, not value, grants trust).
        let mut cfg = Config::default();
        let m0 = cfg.model.clone();
        let mut parsed = ParsedArgs::default();
        parsed.model = Some("   ".to_string());
        parsed.verify_command = Some("".to_string());
        parsed.lessons_file = Some("  ".to_string());
        apply_parsed_overrides(&mut cfg, &parsed);
        assert_eq!(cfg.model, m0);
        assert_eq!(cfg.verify_command, "");
        assert!(cfg.verify_trusted);
        assert_eq!(cfg.lessons_file, "");
        assert!(cfg.lessons_trusted);
        // max_turns clamps through set().
        let mut cfg = Config::default();
        let mut parsed = ParsedArgs::default();
        parsed.max_turns = Some(0);
        apply_parsed_overrides(&mut cfg, &parsed);
        assert_eq!(cfg.max_turns, 1);
        parsed.max_turns = Some(9999);
        apply_parsed_overrides(&mut cfg, &parsed);
        assert_eq!(cfg.max_turns, 200);
        // Parse-error arm: exact envelope, exit 2.
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(parse_error_to(&mut err, "bad flag"), ExitCode::from(2));
        assert_eq!(
            String::from_utf8(err).unwrap(),
            format!("autobuild: bad flag\n\n{HELP}\n")
        );
        // Help arm: verbatim HELP, SUCCESS even when dead.
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(help_to(&mut out), ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(out).unwrap(), HELP);
        let mut fw = FailWriter;
        assert_eq!(help_to(&mut fw), ExitCode::SUCCESS);
    }

    #[test]
    fn main_action_writers_pin_net() {
        // Version/doctor/init arm pins (cycle 776): the
        // main() dispatch arms wrote straight to locked
        // stdout/stderr, so only init_project itself was
        // pinned (cycles 703 and neighbours) while the
        // printed lines, exit codes and write-failure
        // tolerance of the arms were unpinned. The arms now
        // delegate to writer-parameterized helpers with
        // identical output; pinned: version line exact
        // bytes + SUCCESS even on a failing writer, doctor
        // arm emits paint(doctor) + newline with SUCCESS
        // even on a failing writer, init Created/
        // AlreadyExists lines exact with template effects
        // on disk, and the symlinked-.autobuild refusal
        // as FAILURE with the named error on err.
        struct FailWriter;
        impl std::io::Write for FailWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        // Version arm.
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(version_to(&mut out), ExitCode::SUCCESS);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("autobuild {} (Automata · autocodes)\n", theme::VERSION)
        );
        let mut fw = FailWriter;
        assert_eq!(version_to(&mut fw), ExitCode::SUCCESS);
        // Doctor arm (paint passthrough under test capture,
        // but the wiring composes paint + doctor + newline).
        let cfg = Config::default();
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(doctor_to(&cfg, &mut out), ExitCode::SUCCESS);
        let expected = format!(
            "{}\n",
            theme::paint(theme::ACCENT_STRONG, &session::doctor(&cfg))
        );
        assert_eq!(String::from_utf8(out).unwrap(), expected);
        let mut fw = FailWriter;
        assert_eq!(doctor_to(&cfg, &mut fw), ExitCode::SUCCESS);
        // Init arms.
        let base = std::env::temp_dir().join(format!("ab-initactions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = base.clone();
        let config_path = base.join(".autobuild").join("config");
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(init_action_to(&cfg, &mut out, &mut err), ExitCode::SUCCESS);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("Created {} — edit it, then run `autobuild`.\n", config_path.display())
        );
        assert!(err.is_empty());
        assert!(config_path.is_file());
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(init_action_to(&cfg, &mut out, &mut err), ExitCode::SUCCESS);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("Already exists {} — left untouched.\n", config_path.display())
        );
        assert!(err.is_empty());
        // Created arm tolerates a dead stdout (file still made).
        let base2 = base.join("second");
        std::fs::create_dir_all(&base2).unwrap();
        let mut cfg2 = Config::default();
        cfg2.workspace = base2.clone();
        let mut fw = FailWriter;
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(
            init_action_to(&cfg2, &mut fw, &mut err),
            ExitCode::SUCCESS
        );
        assert!(base2.join(".autobuild").join("config").is_file());
        // Symlinked .autobuild: FAILURE + named refusal on err.
        #[cfg(unix)]
        {
            let base3 = base.join("third");
            std::fs::create_dir_all(&base3).unwrap();
            let elsewhere = base.join("elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            std::os::unix::fs::symlink(&elsewhere, base3.join(".autobuild")).unwrap();
            let mut cfg3 = Config::default();
            cfg3.workspace = base3.clone();
            let mut out: Vec<u8> = Vec::new();
            let mut err: Vec<u8> = Vec::new();
            assert_eq!(
                init_action_to(&cfg3, &mut out, &mut err),
                ExitCode::FAILURE
            );
            assert!(out.is_empty());
            let err_text = String::from_utf8_lossy(&err).into_owned();
            assert!(err_text.contains("init failed: refusing symlinked .autobuild path"), "{err_text}");
            assert!(!elsewhere.join("config").exists());
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn traces_export_writer_pins() {
        // export_traces writer pins (cycle 754): success
        // writes the stored lines to the out writer with
        // SUCCESS and an empty err writer; blocked and
        // over-cap stores write nothing to out, name the
        // refusal on err, and FAIL; a failing out writer
        // FAILs; a missing store is an empty SUCCESS.
        use std::io::Write as _;
        struct FailWriter;
        impl std::io::Write for FailWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        fn cfg_for(dir: &std::path::Path) -> Config {
            let mut cfg = Config::default();
            cfg.workspace = dir.to_path_buf();
            cfg
        }
        let base = std::env::temp_dir().join(format!("ab-traceswr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // Success path with two stored entries.
        let store = autobuild_lib::session_store::SessionStore::new(&base);
        store.append("user", "hello traces").unwrap();
        store.append("assistant", "second line").unwrap();
        let cfg = cfg_for(&base);
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(export_traces_to(&cfg, &mut out, &mut err), ExitCode::SUCCESS);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("hello traces"), "{text}");
        assert!(text.contains("second line"), "{text}");
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.ends_with('\n'), "{text}");
        assert!(err.is_empty());
        // Failing out writer: FAILURE (checked writes).
        let mut fw = FailWriter;
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(
            export_traces_to(&cfg, &mut fw, &mut err),
            ExitCode::FAILURE
        );
        // Missing store: empty SUCCESS through the seam.
        let empty_dir = base.join("empty");
        std::fs::create_dir_all(&empty_dir).unwrap();
        let cfg = cfg_for(&empty_dir);
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(export_traces_to(&cfg, &mut out, &mut err), ExitCode::SUCCESS);
        assert!(out.is_empty() && err.is_empty());
        // Over-cap store (sparse, just past 64MiB with a
        // further line after the over-cap segment: a final
        // over-cap line ending the file is counted, not
        // truncated): named refusal on err, nothing on out,
        // FAILURE.
        let sessions = base.join("big").join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        {
            let mut f = std::fs::File::create(sessions.join("session.jsonl")).unwrap();
            use std::io::{Seek as _, SeekFrom};
            f.seek(SeekFrom::Start(64 * 1024 * 1024 + 8)).unwrap();
            f.write_all(b"\ny\n").unwrap();
        }
        let cfg = cfg_for(&base.join("big"));
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        assert_eq!(export_traces_to(&cfg, &mut out, &mut err), ExitCode::FAILURE);
        assert!(out.is_empty());
        let err_text = String::from_utf8_lossy(&err).into_owned();
        assert!(err_text.contains("64MiB"), "{err_text}");
        assert!(err_text.contains("nothing exported"), "{err_text}");
        #[cfg(unix)]
        {
            // Blocked (FIFO) store: named refusal, empty out.
            let dir = base.join("blocked");
            let sessions = dir.join(".autobuild").join("sessions");
            std::fs::create_dir_all(&sessions).unwrap();
            let st = std::process::Command::new("mkfifo")
                .arg(sessions.join("session.jsonl"))
                .status()
                .expect("mkfifo available");
            assert!(st.success(), "mkfifo failed");
            let cfg = cfg_for(&dir);
            let mut out: Vec<u8> = Vec::new();
            let mut err: Vec<u8> = Vec::new();
            assert_eq!(
                export_traces_to(&cfg, &mut out, &mut err),
                ExitCode::FAILURE
            );
            assert!(out.is_empty());
            let err_text = String::from_utf8_lossy(&err).into_owned();
            assert!(err_text.contains("session store blocked"), "{err_text}");
            assert!(err_text.contains("nothing exported"), "{err_text}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cli_io_helpers_differential_fuzz() {
        // CLI IO helpers net (cycle 704): out_line/out_str
        // are the checked-write entry-point prints (false on
        // EPIPE/write error, never panic - cycles 74-76
        // policy); collect_cli_args lossily converts OsString
        // args so non-UTF-8 bytes degrade to U+FFFD instead
        // of panicking like env::args() iteration.
        struct FailWriter;
        impl std::io::Write for FailWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        struct PartialWriter {
            budget: usize,
        }
        impl std::io::Write for PartialWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                if self.budget == 0 {
                    return Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"));
                }
                let n = self.budget.min(buf.len());
                self.budget -= n;
                Ok(n)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        // Success paths: exact bytes.
        let mut buf: Vec<u8> = Vec::new();
        assert!(out_line(&mut buf, "hello"));
        assert_eq!(String::from_utf8_lossy(&buf), "hello\n");
        let mut buf: Vec<u8> = Vec::new();
        assert!(out_line(&mut buf, "a\nb"));
        assert_eq!(String::from_utf8_lossy(&buf), "a\nb\n");
        let mut buf: Vec<u8> = Vec::new();
        assert!(out_str(&mut buf, "no newline"));
        assert_eq!(String::from_utf8_lossy(&buf), "no newline");
        let mut buf: Vec<u8> = Vec::new();
        assert!(out_line(&mut buf, ""));
        assert_eq!(String::from_utf8_lossy(&buf), "\n");
        // Failure paths: false, no panic, whatever the text.
        for text in ["", "x", "long text that cannot be written\nsecond line"] {
            assert!(!out_line(&mut FailWriter, text), "out_line fail {text:?}");
            assert!(!out_line(&mut PartialWriter { budget: 0 }, text));
            if text.is_empty() {
                assert!(out_str(&mut PartialWriter { budget: 0 }, text));
                assert!(out_str(&mut FailWriter, text), "out_str empty ok");
            } else {
                assert!(!out_str(&mut PartialWriter { budget: 0 }, text));
                assert!(!out_str(&mut FailWriter, text), "out_str fail {text:?}");
            }
        }
        // Partial writes: budget smaller than the payload fails;
        // budget covering payload + newline succeeds exactly.
        assert!(!out_str(&mut PartialWriter { budget: 2 }, "hello"));
        assert!(out_str(&mut PartialWriter { budget: 5 }, "hello"));
        assert!(!out_line(&mut PartialWriter { budget: 5 }, "hello"));
        assert!(out_line(&mut PartialWriter { budget: 6 }, "hello"));
        // collect_cli_args: lossy conversion, order preserved.
        assert_eq!(collect_cli_args(std::iter::empty()), Vec::<String>::new());
        assert_eq!(
            collect_cli_args(vec![std::ffi::OsString::from("prog"), std::ffi::OsString::from("--help")].into_iter()),
            vec!["prog".to_string(), "--help".to_string()]
        );
        assert_eq!(
            collect_cli_args(vec![std::ffi::OsString::from("")].into_iter()),
            vec![String::new()]
        );
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt as _;
            let bad = std::ffi::OsString::from_vec(vec![0xff, b'a', 0x80, b'b']);
            assert_eq!(
                collect_cli_args(vec![bad].into_iter()),
                vec!["\u{fffd}a\u{fffd}b".to_string()]
            );
            let mixed = vec![
                std::ffi::OsString::from("ok"),
                std::ffi::OsString::from_vec(vec![0xfe]),
                std::ffi::OsString::from("héllo"),
            ];
            assert_eq!(
                collect_cli_args(mixed.into_iter()),
                vec!["ok".to_string(), "\u{fffd}".to_string(), "héllo".to_string()]
            );
        }
    }

    #[test]
    fn help_text_matches_current_behavior() {
        // Help is an interface too (SWE-agent ACI thesis): stale
        // descriptions mislead. Init also seeds NOTES.md (cycle
        // 303), lessons appends every run outcome (cycles
        // 289-292), and the verify gate arms on shell changes
        // too (cycle 296) - the text must say so.
        assert!(HELP.contains("NOTES.md scaffold"), "init help omits scaffold:\n{HELP}");
        assert!(!HELP.contains("failed runs appended"), "stale lessons claim:\n{HELP}");
        assert!(HELP.contains("run outcomes appended"), "lessons help inaccurate:\n{HELP}");
        assert!(!HELP.contains("after edits;"), "verify help stale:\n{HELP}");
        // mcp-serve executes gated tools/call (cycles 305-312);
        // "discovery server" understates it in --help too.
        assert!(!HELP.contains("discovery server"), "mcp-serve help stale:\n{HELP}");
        assert!(HELP.contains("gated tools/call"), "mcp-serve help omits execution:\n{HELP}");
    }

    #[test]
    fn cli_help_lists_every_flag_and_subcommand() {
        // Slash parity (cycle 345) at CLI level: every long
        // flag and subcommand cli.rs accepts must appear in
        // --help, and every --flag in the USAGE/FLAGS sections
        // must be real (EXAMPLES excluded - they show other
        // tools' flags like cargo's). Short aliases (-h/-V/-y)
        // are deliberately abbreviated in help; the guard
        // covers the documented long forms.
        const LONG_FLAGS: [&str; 19] = [
            "--help", "--version", "--yes", "--allow-shell", "--sandbox-shell", "--unattended", "--tui", "--json", "--session",
            "--model", "--provider", "--max-turns", "--endpoint", "--verify", "--lessons",
            "--verify-commands", "--deny-tools", "--allow-tools", "--allow-shell-prefixes",
        ];
        const SUBCOMMANDS: [&str; 6] = ["doctor", "init", "mcp-serve", "traces", "help", "version"];
        for flag in LONG_FLAGS {
            assert!(HELP.contains(flag), "help omits flag {flag}:\n{HELP}");
        }
        let tokens: Vec<&str> = HELP
            .split_whitespace()
            .map(|t| t.trim_matches(|c| matches!(c, '(' | ')' | ',' | ';' | '"')))
            .collect();
        for sub in SUBCOMMANDS {
            let long = format!("--{sub}");
            assert!(
                tokens.contains(&sub) || tokens.contains(&long.as_str()),
                "help omits subcommand {sub}:\n{HELP}"
            );
        }
        let head = HELP.split("\nEXAMPLES").next().unwrap_or(HELP);
        for tok in head.split_whitespace() {
            let tok = tok.trim_matches(|c| matches!(c, '(' | ')' | ',' | ';' | '"'));
            if tok.starts_with("--") {
                assert!(
                    LONG_FLAGS.contains(&tok),
                    "help advertises unknown flag {tok}:\n{HELP}"
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn cli_args_lossy_instead_of_panic_on_non_utf8() {
        // env::args() panics on non-UTF-8 argv (verified live:
        // exit 101 on b"\xff\xfe prompt"). args_os + lossy must
        // degrade invalid bytes to U+FFFD and keep valid args
        // byte-identical.
        use std::os::unix::ffi::OsStringExt as _;
        let raw = vec![
            std::ffi::OsString::from_vec(vec![0xff, 0xfe]),
            std::ffi::OsString::from("plain"),
            std::ffi::OsString::from_vec("--model".bytes().collect()),
        ];
        let got = collect_cli_args(raw.into_iter());
        assert_eq!(
            got,
            vec![
                "\u{fffd}\u{fffd}".to_string(),
                "plain".to_string(),
                "--model".to_string()
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn init_refuses_symlinked_autobuild_dir() {
        // init create_dir_all + create_new followed a planted
        // .autobuild symlink and wrote the template OUTSIDE the
        // workspace (session/policy parity: never follow a
        // symlinked .autobuild component).
        let base = std::env::temp_dir().join(format!("ab-initsym-{}", std::process::id()));
        let ws = base.join("ws");
        let outside = base.join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join(".autobuild")).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = ws.clone();
        assert!(init_project(&cfg).is_err(), "init followed .autobuild symlink");
        assert!(
            !outside.join("config").exists(),
            "init wrote config outside the workspace"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cli_writes_survive_broken_pipe() {
        // println!/eprintln! panic on EPIPE: `--help | head -1`
        // or a closed stdout must not crash the CLI entry prints.
        struct BrokenWriter;
        impl std::io::Write for BrokenWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut sink = BrokenWriter;
        assert!(!out_line(&mut sink, "hello"));
        assert!(!out_str(&mut sink, "hello"));
        let mut buf: Vec<u8> = Vec::new();
        assert!(out_line(&mut buf, "hello"));
        assert_eq!(String::from_utf8_lossy(&buf), "hello\n");
    }
}

#[derive(Debug)]
enum InitOutcome {
    Created(std::path::PathBuf),
    AlreadyExists(std::path::PathBuf),
}

/// Seed the NOTES.md progress scaffold the loop resumes into
/// context (cycle 301; doctor shows it, cycle 302). Presence-
/// based and create_new: an existing NOTES.md (user or agent
/// content) is never overwritten, and a symlink at the path
/// fails closed with AlreadyExists instead of being followed.
/// Best-effort: init's contract is the config template; a
/// failed seed (exotic races) leaves doctor honestly reporting
/// notes absent rather than failing the whole init.
fn seed_notes_scaffold(workspace: &std::path::Path) {
    let notes = workspace.join("NOTES.md");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&notes)
    {
        use std::io::Write as _;
        let _ = f.write_all(
            b"# NOTES\n\n## Status\n\n(new project - record what is done here as work progresses)\n\n## Feature checklist\n\n- [ ] (list each required behavior here; check off only after verifying it end-to-end)\n\n## Remaining\n\n## Decisions / dead ends\n",
        );
    }
}

/// `autobuild traces`: export the on-disk session transcript as
/// JSONL (one {"role":...,"content":...} object per line) for
/// inspection in other tools. Bounded like every other store
/// read: a blocked store exports nothing with a named refusal;
/// a store past the 64MiB counting cap is refused by name
/// rather than partially exported. Missing store exports
/// nothing and succeeds (empty trace).
#[cfg(test)]
fn once_to(
    cfg: &Config,
    prompt: &str,
    approved: bool,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> ExitCode {
    once_core(cfg, prompt, approved, false, out, err)
}

fn session_store_for(
    cfg: &Config,
    name: Option<&str>,
) -> Result<autobuild_lib::session_store::SessionStore, String> {
    match name {
        Some(n) => autobuild_lib::session_store::SessionStore::named(&cfg.workspace, n),
        None => Ok(autobuild_lib::session_store::SessionStore::new(&cfg.workspace)),
    }
}

#[cfg(test)]
fn once_core(
    cfg: &Config,
    prompt: &str,
    approved: bool,
    json: bool,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> ExitCode {
    let store = autobuild_lib::session_store::SessionStore::new(&cfg.workspace);
    once_core_store(cfg, prompt, approved, json, &store, out, err)
}

fn once_core_store(
    cfg: &Config,
    prompt: &str,
    approved: bool,
    json: bool,
    store: &autobuild_lib::session_store::SessionStore,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> ExitCode {
    let mut agent = Agent::new(cfg);
    // Resume continuity only where a session store already
    // exists (prior interactive use or --session naming one);
    // fresh one-shot and benchmark workspaces stay pristine,
    // and only a resumed workspace gets this turn appended
    // back to its store.
    let seeded = session::seed_from_store(&mut agent, store);
    let result = agent.run(prompt, approved);
    if seeded > 0 {
        let _ = store.append("user", prompt);
        let _ = store.append("assistant", &result.summary);
    }
    // Discoverability: one-shot exits lose the in-memory
    // stack view, but the journal persists — tell the
    // operator the edits remain undoable interactively.
    let depth = agent.undo_depth();
    if json {
        let line = session::turn_result_json(prompt, &result, depth);
        let _ = out_line(out, &line);
    } else {
        let _ = session::render_turn_to(out, prompt, &result);
    }
    if depth > 0 {
        out_line(
            err,
            &format!(
                "note: {depth} turn(s) of edits are undoable from an interactive session (/undo)\n"
            ),
        );
    }
    // Degraded-mode discoverability (cycle 590):
    // a run that ended with reasoning stickily
    // dropped says so instead of leaving it silent
    // in unattended logs.
    if let Some(note) = reasoning_drop_note(&agent) {
        out_line(err, note);
    }
    // Honest exit codes: headless callers branch on failure,
    // incomplete stops and cancellation instead of a blanket 0.
    ExitCode::from(result.status().exit_code())
}

fn parse_error_to<W: std::io::Write + ?Sized>(err: &mut W, e: &str) -> ExitCode {
    out_line(err, &format!("autobuild: {e}\n\n{HELP}"));
    ExitCode::from(2)
}

fn help_to<W: std::io::Write + ?Sized>(out: &mut W) -> ExitCode {
    out_str(out, HELP);
    ExitCode::SUCCESS
}

fn apply_parsed_overrides(cfg: &mut Config, parsed: &ParsedArgs) {
    if parsed.allow_shell {
        cfg.allow_shell = true;
    }
    if parsed.sandbox_shell {
        cfg.set("sandbox_shell", "true");
    }
    if parsed.unattended {
        cfg.set("auto_approve", "true");
    }
    if let Some(v) = &parsed.model {
        cfg.set("model", v);
    }
    if let Some(v) = &parsed.provider {
        cfg.set("provider", v);
    }
    if let Some(v) = &parsed.endpoint {
        cfg.set("endpoint", v);
    }
    if let Some(v) = parsed.max_turns {
        cfg.set("max_turns", &v.to_string());
    }
    if let Some(v) = &parsed.verify_command {
        cfg.set("verify_command", v);
        cfg.verify_trusted = true;
    }
    if let Some(v) = &parsed.verify_commands {
        cfg.set("verify_commands", v);
        cfg.verify_trusted = true;
    }
    if let Some(v) = &parsed.lessons_file {
        cfg.set("lessons_file", v);
        cfg.lessons_trusted = true;
    }
    if let Some(v) = &parsed.deny_tools {
        cfg.set("deny_tools", v);
    }
    if let Some(v) = &parsed.allow_tools {
        cfg.set("allow_tools", v);
    }
    if let Some(v) = &parsed.allow_shell_prefixes {
        cfg.set("allow_shell_prefixes", v);
    }
}

fn version_to<W: std::io::Write + ?Sized>(out: &mut W) -> ExitCode {
    out_line(out, &format!("autobuild {} (Automata · autocodes)", theme::VERSION));
    ExitCode::SUCCESS
}

fn doctor_to<W: std::io::Write + ?Sized>(cfg: &Config, out: &mut W) -> ExitCode {
    out_line(out, &theme::paint(theme::ACCENT_STRONG, &session::doctor(cfg)));
    ExitCode::SUCCESS
}

fn init_action_to(
    cfg: &Config,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> ExitCode {
    match init_project(cfg) {
        Ok(InitOutcome::Created(p)) => {
            out_line(out, &format!("Created {} — edit it, then run `autobuild`.", p.display()));
            ExitCode::SUCCESS
        }
        Ok(InitOutcome::AlreadyExists(p)) => {
            out_line(out, &format!("Already exists {} — left untouched.", p.display()));
            ExitCode::SUCCESS
        }
        Err(e) => {
            out_line(err, &format!("init failed: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn export_traces(cfg: &Config, session: Option<&str>) -> ExitCode {
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    let store = match session_store_for(cfg, session) {
        Ok(s) => s,
        Err(e) => {
            out_line(&mut err, &format!("traces: {e}"));
            return ExitCode::from(2);
        }
    };
    export_traces_to_store(&store, &mut out, &mut err)
}

#[cfg(test)]
fn export_traces_to<W: std::io::Write>(
    cfg: &Config,
    out: &mut W,
    err: &mut dyn std::io::Write,
) -> ExitCode {
    let store = autobuild_lib::session_store::SessionStore::new(&cfg.workspace);
    export_traces_to_store(&store, out, err)
}

fn export_traces_to_store<W: std::io::Write>(
    store: &autobuild_lib::session_store::SessionStore,
    out: &mut W,
    err: &mut dyn std::io::Write,
) -> ExitCode {
    let lines = match store.export_lines() {
        Ok(lines) => lines,
        Err("blocked") => {
            out_line(
                err,
                "traces: session store blocked (symlinked, non-regular, or unreadable path); nothing exported",
            );
            return ExitCode::FAILURE;
        }
        Err(_) => {
            out_line(
                err,
                "traces: session store exceeds the 64MiB export cap; nothing exported",
            );
            return ExitCode::FAILURE;
        }
    };
    for line in &lines {
        if !out_line(out, line) {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// `init` in a Git repo also gitignores `.autobuild/` so session
/// transcripts and undo backups are not committed by `git add .`.
fn ensure_autobuild_gitignored(workspace: &std::path::Path) {
    if !workspace.join(".git").exists() {
        return;
    }
    let gi = workspace.join(".gitignore");
    let existing = std::fs::read_to_string(&gi).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == ".autobuild/" || l.trim() == ".autobuild") {
        return;
    }
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&gi) {
        if !existing.is_empty() && !existing.ends_with('\n') {
            let _ = f.write_all(b"\n");
        }
        let _ = f.write_all(b".autobuild/\n");
    }
}

fn init_project(cfg: &Config) -> std::io::Result<InitOutcome> {
    let dir = cfg.workspace.join(".autobuild");
    // Never follow a planted .autobuild symlink: create_dir_all
    // would happily write the template outside the workspace.
    // (Only the final component is checked - a symlinked
    // workspace path itself, e.g. /tmp on macOS, is normal.)
    if dir
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing symlinked .autobuild path",
        ));
    }
    std::fs::create_dir_all(&dir)?;
    ensure_autobuild_gitignored(&cfg.workspace);
    seed_notes_scaffold(&cfg.workspace);
    let file = dir.join("config");
    if file.exists() {
        return Ok(InitOutcome::AlreadyExists(file));
    }
    // create_new closes the check-then-write race: a concurrent
    // init (or a pre-planted path) yields AlreadyExists instead
    // of a clobbered template.
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
        Ok(mut f) => {
            use std::io::Write as _;
            f.write_all(
                b"# Autobuild project config \xe2\x80\x94 key=value, env vars override these.\n\
                 model=meta/muse-ember-1.1:free\nprovider=http\nallow_shell=false\n\
                 # endpoint=https://api.autobuild.local/v1/chat/completions\n",
            )?;
            Ok(InitOutcome::Created(file))
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Ok(InitOutcome::AlreadyExists(file))
        }
        Err(e) => Err(e),
    }
}
